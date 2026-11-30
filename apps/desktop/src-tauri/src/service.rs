//! Background service: keeps the device registered on the signaling server, answers
//! incoming sessions (password + local user approval, then screen sharing) and opens
//! sessions towards partners (receiving their screen). Reports to the UI through the
//! `service` event; video frames go through a per-session binary channel.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use signaling_proto::{ClientMessage, ErrorCode, PeerId, ServerMessage, SessionId};
use stream::session::{self, HostCommand, HostEvent, ViewerCommand, ViewerEvent};
use stream::{Source, StreamConfig};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

use crate::store::{DeviceGroup, HostPermissions, SavedDevice, Store};
use transport::handshake::{self, Access, HandshakeError, Refusal};
use transport::video::VideoSender;
use transport::{
    ConnectionState, DataChannel, PeerSession, Role, SessionChannels, SessionInfo, SignalingClient,
    TrackRemote, diag,
};

/// Signaling on Cloudflare Workers (ADR 0035); the server address is never shown in the UI.
pub const SERVER: &str = "wss://kronos-signaling.kronos-signaling.workers.dev/ws";
const RETRY_DELAY: Duration = Duration::from_secs(3);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Time allowed for ICE + DTLS before declaring the peer unreachable.
const OPEN_TIMEOUT: Duration = Duration::from_secs(20);
/// How long the host user has to accept an incoming connection.
pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(30);
/// Viewer waits for password check + host approval (temporary password).
const AUTH_TIMEOUT: Duration = Duration::from_secs(45);
/// With the personal password nobody has to click: the answer comes at once.
const PERSONAL_AUTH_TIMEOUT: Duration = Duration::from_secs(15);
/// After refusing, the host keeps the channel open briefly so the reason reaches the viewer.
const REFUSAL_LINGER: Duration = Duration::from_secs(2);
/// Wrong guesses of the temporary password before it is replaced (ADR 0039), from everyone.
const MAX_TEMPORARY_FAILURES: u32 = 10;
/// Wrong guesses from one partner (device id) that make it wait: someone guessing cannot
/// alone get the password replaced over and over while the real partner types it.
const MAX_SOURCE_FAILURES: usize = 3;
/// Wrong guesses of the personal password that block unattended access for a while.
const MAX_PERSONAL_FAILURES: usize = 5;
const FAILED_ATTEMPTS_WINDOW: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    Connecting,
    Online,
    Offline,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub link: Link,
    /// Formatted id ("123 456 789") once registered.
    pub id: Option<String>,
    /// Password partners must enter to connect to this device.
    pub password: String,
    /// A personal password is set: owners can connect without approval.
    pub unattended: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiEvent {
    Status(Status),
    /// Online state of the saved devices asked about so far (id digits → online);
    /// `None` while unknown.
    Presence {
        devices: Option<HashMap<String, bool>>,
    },
    Log {
        level: &'static str,
        message: String,
    },
    /// A partner with the right password is waiting for the local user's decision.
    ApprovalRequest {
        session: SessionId,
        peer: String,
        timeout_secs: u64,
    },
    ApprovalClosed {
        session: SessionId,
    },
    /// We are watching a partner's screen: the UI should open the viewer and attach a channel.
    ViewOpened {
        session: SessionId,
        peer: String,
        /// The partner's user name, if it set one.
        peer_name: Option<String>,
    },
    ViewSize {
        session: SessionId,
        width: u32,
        height: u32,
        /// Encoded by the partner's video chip (true) or processor (false); None: older host.
        hardware: Option<bool>,
    },
    ViewRtt {
        session: SessionId,
        ms: f64,
    },
    /// The picture had to be resynced (keyframe requested).
    ViewResync {
        session: SessionId,
    },
    /// Traffic of the session and CPU/memory of this app, every second while viewing.
    ViewStats {
        session: SessionId,
        rx_kbps: u32,
        tx_kbps: u32,
        cpu: Option<f32>,
        ram_mb: Option<u32>,
    },
    /// CPU/memory the partner's app uses.
    ViewPartnerUsage {
        session: SessionId,
        cpu: f32,
        ram_mb: u32,
    },
    /// Clipboard sharing turned on/off for a viewer session.
    ViewClipboard {
        session: SessionId,
        enabled: bool,
    },
    /// The partner's pointer shape: the CSS `cursor` value for the picture (ADR 0077).
    ViewCursor {
        session: SessionId,
        css: String,
    },
    /// The partner's sound is (no longer) playing.
    ViewAudio {
        session: SessionId,
        enabled: bool,
    },
    /// Short message for the viewer window (e.g. files received on the clipboard).
    ViewNotice {
        session: SessionId,
        message: String,
    },
    /// A chat message from the partner, to show in the viewer window.
    ViewChat {
        session: SessionId,
        text: String,
    },
    /// A chat message from a partner we are sharing with, for the main window.
    HostChat {
        session: SessionId,
        peer: String,
        text: String,
    },
    /// We wrote in the chat of a shared session from `window` (the others show it too).
    HostChatSent {
        session: SessionId,
        text: String,
        window: String,
    },
    /// Devices of this app found on the local network (connectable without the server).
    LanPeers {
        peers: Vec<LanPeerView>,
    },
    /// The partner adapted the stream to the available bandwidth.
    ViewQuality {
        session: SessionId,
        kbps: u32,
        fps: u32,
        limited: bool,
    },
    /// The partner's monitors and the one being shown.
    ViewDisplays {
        session: SessionId,
        displays: Vec<protocol::DisplayInfo>,
        current: u32,
        os: Option<String>,
    },
    /// The partner has no screen to share yet (e.g. no monitor): the session stays open.
    ViewNoScreen {
        session: SessionId,
        message: String,
    },
    /// The partner's screen can be watched but not controlled.
    ViewControlUnavailable {
        session: SessionId,
        message: String,
    },
    ViewClosed {
        session: SessionId,
        reason: String,
        /// The partner quit to install an update: the viewer window closes by itself.
        updating: bool,
        /// We connect again by ourselves (see [`Reconnect`]): no summary, the window closes.
        reconnect: bool,
        /// How long the session lasted, for the end-of-session popup.
        duration_secs: u64,
    },
    /// We stopped trying to connect again to this device (see [`Reconnect`]).
    ReconnectFailed {
        peer: String,
    },
    /// Our screen is being shared with a partner.
    HostingStarted {
        session: SessionId,
        peer: String,
    },
    /// A clipboard file transfer of this session moved on (viewer window or main window).
    Transfer {
        session: SessionId,
        sending: bool,
        done: u64,
        total: u64,
        bytes_per_sec: u64,
        finished: bool,
    },
    /// A copy of the file manager moved on.
    FsProgress {
        session: SessionId,
        req: u32,
        sending: bool,
        done: u64,
        total: u64,
        bytes_per_sec: u64,
    },
    /// A copy of the file manager ended: the names the items got, or why it failed.
    FsDone {
        session: SessionId,
        req: u32,
        upload: bool,
        names: Vec<String>,
        error: Option<String>,
    },
    /// The partner blocked (or unblocked) this computer's own mouse and keyboard.
    HostingInputBlocked {
        session: SessionId,
        blocked: bool,
    },
    /// The partner has not answered for a few seconds (the window says it is waiting).
    ViewSilent {
        session: SessionId,
        silent: bool,
    },
    /// The partner's own mouse and keyboard are (no longer) blocked.
    ViewInputBlocked {
        session: SessionId,
        blocked: bool,
    },
    /// The partner may set its screen to this window's size (ADR 0061).
    ViewResolutionAdjustable {
        session: SessionId,
    },
    /// The resolutions we may pick for the partner's screen (empty: none), the one it has and
    /// its user's own (ADR 0069).
    ViewDisplayModes {
        session: SessionId,
        modes: Vec<protocol::ScreenMode>,
        current: protocol::ScreenMode,
        user: protocol::ScreenMode,
    },
    /// Disconnecting: the partner's resolution is being set back first.
    ViewRestoringResolution {
        session: SessionId,
    },
    /// The partner set our shared screen to `mode` (`None`: back to our own resolution).
    HostingResolution {
        session: SessionId,
        mode: Option<protocol::ScreenMode>,
    },
    HostingEnded {
        session: SessionId,
        peer: String,
        duration_secs: u64,
    },
    /// Which network path a session uses (shown in the viewer toolbar and host banner).
    ConnectionPath {
        session: SessionId,
        path: Option<transport::ConnectionPath>,
    },
}

/// How we authenticate to a partner.
#[derive(Clone)]
pub struct Credential {
    /// Temporary password as typed, or the derived personal secret.
    secret: String,
    personal: bool,
}

/// Connecting again by ourselves to a device whose session ended without anyone ending
/// it: a Windows computer whose user logged on or off (the app and the host before login
/// hand over), restarted, or lost the network. Only with the personal password (nobody has
/// to accept); retried while the device is offline, until `until`.
struct Reconnect {
    target: PeerId,
    credential: Credential,
    until: Instant,
}

/// How long we keep trying to connect again (a restart takes a minute or two).
const RECONNECT_FOR: Duration = Duration::from_secs(150);
const RECONNECT_EVERY: Duration = Duration::from_secs(3);

/// Asks the service loop to connect to the device again in a moment.
fn reconnect_later(app: &AppHandle, shared: &Arc<Shared>) {
    let (app, shared) = (app.clone(), shared.clone());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(RECONNECT_EVERY).await;
        let again = shared
            .reconnect
            .lock()
            .unwrap()
            .as_ref()
            .filter(|r| Instant::now() < r.until)
            .map(|r| (r.target.clone(), r.credential.clone()));
        match again {
            Some((target, credential)) => {
                let _ = shared
                    .commands
                    .send(Command::Connect { target, credential });
            }
            None => give_up_reconnect(&app, &shared),
        }
    });
}

/// No more attempts: the viewer window still waiting says so.
fn give_up_reconnect(app: &AppHandle, shared: &Shared) {
    if let Some(r) = shared.reconnect.lock().unwrap().take() {
        log(app, "warn", format!("{} non è tornato online", r.target));
        emit(
            app,
            UiEvent::ReconnectFailed {
                peer: r.target.to_string(),
            },
        );
    }
}

enum Command {
    Connect {
        target: PeerId,
        credential: Credential,
    },
    /// Like `Connect`, but through the server only: the direct LAN attempt already failed.
    ConnectViaServer {
        target: PeerId,
        credential: Credential,
    },
    /// Abort connections still being set up (the "Annulla" button).
    CancelConnect,
    /// Ask the server again which saved devices are online (list shown or changed).
    RefreshPresence,
    /// Close this session's connection for good (the summary was acknowledged).
    EndSession(SessionId),
    /// Host before login: someone logged on, leave the server to their app (ADR 0056).
    #[cfg_attr(not(windows), allow(dead_code))]
    Retire,
}

/// A device of this app seen on the local network.
#[derive(Debug, Clone, Serialize)]
pub struct LanPeerView {
    pub id: String,
    /// Computer name the device announces.
    pub host: String,
    /// Name given by the user on this computer, if any.
    pub alias: Option<String>,
}

/// A saved device as shown in the UI (no secret).
#[derive(Debug, Clone, Serialize)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    /// Folder it is in, if any.
    pub group: Option<String>,
}

enum Internal {
    SessionDone(SessionId),
    /// A peer connected to us directly over the LAN (we are the host).
    LanIncoming(transport::lan::LanSession),
}

/// Control handle of a session we are sharing our screen in.
struct HostCtl {
    commands: UnboundedSender<HostCommand>,
    partner: PeerId,
}

/// Control handle of a session we are viewing.
struct ViewerCtl {
    commands: UnboundedSender<ViewerCommand>,
    /// The device viewed: a new session to it replaces this one.
    partner: PeerId,
    /// Binary channel to the UI, attached once the viewer screen is ready.
    frames: Option<Channel<InvokeResponseBody>>,
    /// Frames sent to the UI and not yet acknowledged as processed.
    in_flight: u32,
    /// The UI fell behind: drop frames until it catches up and a keyframe arrives.
    resyncing: bool,
    /// Events for the viewer window produced before it attached (it opens asynchronously).
    backlog: Vec<UiEvent>,
    /// Browses the partner's files, once its channel is open (`None` with older hosts).
    fs: Option<Arc<stream::fs::FsClient>>,
}

/// Viewer events kept for a window that has not attached yet; older ones are dropped.
const MAX_BACKLOG: usize = 256;

/// Frames the UI may lag behind before we stop feeding it and resync with a keyframe:
/// ~0.2 s at 60 fps, ~0.4 s at 30 (software encoding). More only shows older pictures
/// (2.3.4 allowed 30: a full second behind at 30 fps). A window in the background
/// (WebView2 throttles it) would otherwise queue minutes of video.
const MAX_FRAMES_IN_FLIGHT: u32 = 12;
/// Lag at which a resyncing UI is considered caught up again.
const RESUME_FRAMES_IN_FLIGHT: u32 = 3;

/// Longest chat message shown; the rest is cut.
const MAX_CHAT_CHARS: usize = 4000;
/// Chat messages accepted from a partner per [`CHAT_WINDOW`]; more are dropped.
const MAX_CHAT_MESSAGES: u32 = 20;
const CHAT_WINDOW: Duration = Duration::from_secs(10);

/// One line of a shared session's chat.
#[derive(Debug, Clone, Serialize)]
pub struct ChatLine {
    pub mine: bool,
    pub text: String,
}

/// Chat lines kept per shared session (for the floating chat window).
const MAX_CHAT_HISTORY: usize = 200;

/// Keeps a partner from flooding the chat with it.
#[derive(Default)]
struct ChatLimiter {
    window: Option<Instant>,
    count: u32,
}

impl ChatLimiter {
    /// The message to show (cut to [`MAX_CHAT_CHARS`]), or `None` to drop it.
    fn accept(&mut self, mut text: String) -> Option<String> {
        if self.window.is_none_or(|t| t.elapsed() > CHAT_WINDOW) {
            self.window = Some(Instant::now());
            self.count = 0;
        }
        self.count += 1;
        if self.count > MAX_CHAT_MESSAGES {
            return None;
        }
        if let Some((end, _)) = text.char_indices().nth(MAX_CHAT_CHARS) {
            text.truncate(end);
        }
        Some(text)
    }
}

/// Wrong password guesses, per password (ADR 0039).
#[derive(Default)]
struct Attempts {
    /// Wrong guesses of the current temporary password.
    temporary: u32,
    /// Recent wrong guesses of the temporary password, by partner.
    by_source: HashMap<String, VecDeque<Instant>>,
    /// Guesses of the personal password within [`FAILED_ATTEMPTS_WINDOW`]: each one counts
    /// as wrong from the moment it starts until it checks out, so guesses made in parallel
    /// cannot get past the limit.
    personal: VecDeque<Instant>,
}

/// State shared between the service task, its spawned tasks and Tauri commands.
struct Shared {
    status: Mutex<Status>,
    /// Online state of the saved devices (id digits → connected to the server now);
    /// `None` while unknown (offline, or a server without presence).
    presence: Mutex<Option<HashMap<String, bool>>>,
    approvals: Mutex<HashMap<SessionId, oneshot::Sender<bool>>>,
    attempts: Mutex<Attempts>,
    viewers: Mutex<HashMap<SessionId, ViewerCtl>>,
    hosting: Mutex<HashMap<SessionId, HostCtl>>,
    /// Chat of each shared session, for the floating chat window opened later.
    host_chats: Mutex<HashMap<SessionId, Vec<ChatLine>>>,
    /// Hosting sessions opened with the personal password: ended when it is removed or
    /// changed.
    unattended: Mutex<HashSet<SessionId>>,
    /// Derived personal secret of this device (unattended access), if enabled.
    personal: Mutex<Option<String>>,
    /// Our user name, shown to partners (none: they see only our id).
    display_name: Mutex<Option<String>>,
    /// Outgoing sessions still connecting/authenticating: cancel them with a reason.
    connecting: Mutex<HashMap<SessionId, oneshot::Sender<String>>>,
    /// LAN discovery (peers on the local network), when this device's id is known.
    lan: Mutex<Option<Arc<transport::lan::LanDiscovery>>>,
    /// Host before login only: the user's app took over; finish the open sessions and exit.
    retired: AtomicBool,
    /// A device we connect to again by ourselves, if any.
    reconnect: Mutex<Option<Reconnect>>,
    /// The service loop's commands (for connecting again from a session's task).
    commands: UnboundedSender<Command>,
    store: Store,
}

impl Shared {
    /// Replaces the temporary password and tells the UI.
    fn rotate_password(&self, app: &AppHandle) -> Status {
        let status = {
            let mut status = self.status.lock().unwrap();
            status.password = transport::generate_password();
            status.clone()
        };
        self.attempts.lock().unwrap().temporary = 0;
        emit(app, UiEvent::Status(status.clone()));
        status
    }

    fn password(&self) -> String {
        self.status.lock().unwrap().password.clone()
    }

    /// Records a wrong guess of the temporary password: it is replaced after a few failures,
    /// so trying passwords is pointless and nobody else gets locked out.
    fn record_failure(&self, app: &AppHandle, source: &str) {
        let replace = {
            let mut attempts = self.attempts.lock().unwrap();
            attempts
                .by_source
                .entry(source.to_owned())
                .or_default()
                .push_back(Instant::now());
            attempts.temporary += 1;
            attempts.temporary >= MAX_TEMPORARY_FAILURES
        };
        if replace {
            self.rotate_password(app);
            log(
                app,
                "warn",
                "troppe password errate: la password temporanea è stata cambiata",
            );
        }
    }

    /// Too many wrong guesses of the temporary password from this partner lately.
    fn source_locked_out(&self, source: &str) -> bool {
        let mut attempts = self.attempts.lock().unwrap();
        attempts.by_source.retain(|_, times| {
            while times
                .front()
                .is_some_and(|t| t.elapsed() > FAILED_ATTEMPTS_WINDOW)
            {
                times.pop_front();
            }
            !times.is_empty()
        });
        attempts
            .by_source
            .get(source)
            .is_some_and(|times| times.len() >= MAX_SOURCE_FAILURES)
    }

    /// Starts a guess of the personal password, counted as wrong until [`Self::personal_ok`];
    /// `None` when there were too many lately (unattended access is paused).
    fn personal_attempt(&self) -> Option<Instant> {
        let mut attempts = self.attempts.lock().unwrap();
        while attempts
            .personal
            .front()
            .is_some_and(|t| t.elapsed() > FAILED_ATTEMPTS_WINDOW)
        {
            attempts.personal.pop_front();
        }
        if attempts.personal.len() >= MAX_PERSONAL_FAILURES {
            return None;
        }
        let now = Instant::now();
        attempts.personal.push_back(now);
        Some(now)
    }

    /// The guess started at `started` was right: it no longer counts, and it is accepted only
    /// if the others did not reach the limit meanwhile.
    fn personal_ok(&self, started: Instant) -> bool {
        let mut attempts = self.attempts.lock().unwrap();
        if let Some(i) = attempts.personal.iter().position(|t| *t == started) {
            attempts.personal.remove(i);
        }
        attempts.personal.len() < MAX_PERSONAL_FAILURES
    }

    /// Emits an event for a viewer window, or keeps it until the window attaches.
    /// Keeps the last lines of a shared session's chat.
    fn host_chat_line(&self, session: SessionId, mine: bool, text: &str) {
        let mut chats = self.host_chats.lock().unwrap();
        let lines = chats.entry(session).or_default();
        if lines.len() >= MAX_CHAT_HISTORY {
            lines.remove(0);
        }
        lines.push(ChatLine {
            mine,
            text: text.to_owned(),
        });
    }

    fn view_event(&self, app: &AppHandle, session: SessionId, event: UiEvent) {
        if let Some(viewer) = self.viewers.lock().unwrap().get_mut(&session)
            && viewer.frames.is_none()
        {
            if viewer.backlog.len() >= MAX_BACKLOG {
                viewer.backlog.remove(0);
            }
            viewer.backlog.push(event);
            return;
        }
        emit(app, event);
    }

    fn send_frame(&self, session: SessionId, frame: &transport::video::VideoFrame) {
        let mut viewers = self.viewers.lock().unwrap();
        let Some(viewer) = viewers.get_mut(&session) else {
            return;
        };
        let Some(channel) = viewer.frames.as_ref() else {
            return;
        };
        if viewer.in_flight >= MAX_FRAMES_IN_FLIGHT && !viewer.resyncing {
            tracing::info!(
                session,
                "UI behind on video, dropping frames until it catches up"
            );
            viewer.resyncing = true;
        }
        if viewer.resyncing {
            // Deltas would reference dropped frames: wait for a keyframe, and only send it
            // once the UI has drained what it already has (see `frames_consumed`).
            if !frame.keyframe || viewer.in_flight > RESUME_FRAMES_IN_FLIGHT {
                return;
            }
            viewer.resyncing = false;
        }
        viewer.in_flight += 1;
        // [keyframe: u8][timestamp µs: u64 LE][Annex B access unit]
        let timestamp_us = u64::from(frame.rtp_timestamp) * 1000 / 90;
        let mut buf = Vec::with_capacity(9 + frame.data.len());
        buf.push(u8::from(frame.keyframe));
        buf.extend_from_slice(&timestamp_us.to_le_bytes());
        buf.extend_from_slice(&frame.data);
        let _ = channel.send(InvokeResponseBody::Raw(buf));
    }

    /// The UI processed `count` frames.
    fn frames_consumed(&self, session: SessionId, count: u32) {
        let mut viewers = self.viewers.lock().unwrap();
        let Some(viewer) = viewers.get_mut(&session) else {
            return;
        };
        viewer.in_flight = viewer.in_flight.saturating_sub(count);
        // Caught up while resyncing: ask for a fresh picture now.
        if viewer.resyncing && viewer.in_flight <= RESUME_FRAMES_IN_FLIGHT {
            let _ = viewer.commands.send(ViewerCommand::RequestKeyframe);
        }
    }
}

/// Handle stored in Tauri state; commands go to the service task.
pub struct Service {
    commands: UnboundedSender<Command>,
    shared: Arc<Shared>,
    app: AppHandle,
}

impl Service {
    /// `data_dir` keeps the device key (so the id never changes) and the small JSON files.
    pub fn start(app: AppHandle, data_dir: PathBuf) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&data_dir)?;
        // A resolution a crashed run left changed comes back first (ADR 0069).
        let marker = data_dir.join("resolution-changed");
        stream::restore_after_crash(&marker);
        stream::set_resolution_marker(marker);
        let device_key = load_or_create_key(&data_dir.join("device.key"))?;
        let store = Store::new(Some(data_dir));
        let personal = store.personal_secret();
        let (commands, rx) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared {
            presence: Mutex::new(None),
            status: Mutex::new(Status {
                link: Link::Connecting,
                id: None,
                password: transport::generate_password(),
                unattended: personal.is_some(),
                error: None,
            }),
            approvals: Mutex::new(HashMap::new()),
            attempts: Mutex::new(Attempts::default()),
            viewers: Mutex::new(HashMap::new()),
            hosting: Mutex::new(HashMap::new()),
            host_chats: Mutex::new(HashMap::new()),
            unattended: Mutex::new(HashSet::new()),
            personal: Mutex::new(personal),
            display_name: Mutex::new(store.display_name()),
            connecting: Mutex::new(HashMap::new()),
            lan: Mutex::new(None),
            retired: AtomicBool::new(false),
            reconnect: Mutex::new(None),
            commands: commands.clone(),
            store,
        });
        let ctx = Ctx {
            app: app.clone(),
            device_key,
            shared: shared.clone(),
            commands: commands.clone(),
        };
        if crate::logon_host() {
            watch_logon(commands.clone());
        }
        tauri::async_runtime::spawn(run(ctx, rx));
        Ok(Self {
            commands,
            shared,
            app,
        })
    }

    pub fn status(&self) -> Status {
        self.shared.status.lock().unwrap().clone()
    }

    /// Connects with the partner's temporary password (the partner must approve).
    pub fn connect(&self, target: PeerId, password: String) {
        let credential = Credential {
            secret: password,
            personal: false,
        };
        let _ = self.commands.send(Command::Connect { target, credential });
    }

    /// Connects with the partner's personal password (no approval); optionally remembers
    /// the device under `save_as`.
    pub fn connect_personal(
        &self,
        target: PeerId,
        password: &str,
        save_as: Option<String>,
    ) -> Result<(), String> {
        let secret = transport::derive_personal_secret(password, target.as_str());
        if let Some(name) = save_as {
            self.shared
                .store
                .save_device(SavedDevice {
                    id: target.as_str().to_owned(),
                    name,
                    secret: secret.clone(),
                    group: None,
                })
                .map_err(|e| format!("impossibile salvare il dispositivo: {e}"))?;
        }
        let credential = Credential {
            secret,
            personal: true,
        };
        let _ = self.commands.send(Command::Connect { target, credential });
        Ok(())
    }

    /// The saved devices with their secrets (text mode, ADR 0080).
    pub(crate) fn saved_devices(&self) -> Vec<SavedDevice> {
        self.shared.store.devices()
    }

    pub fn connect_device(&self, id: &str) -> Result<(), String> {
        let id: String = id.chars().filter(|c| !c.is_whitespace()).collect();
        let device = self
            .shared
            .store
            .devices()
            .into_iter()
            .find(|d| d.id == id)
            .ok_or("dispositivo non trovato")?;
        let target: PeerId = device.id.parse()?;
        let credential = Credential {
            secret: device.secret,
            personal: true,
        };
        let _ = self.commands.send(Command::Connect { target, credential });
        Ok(())
    }

    pub fn cancel_connect(&self) {
        let _ = self.commands.send(Command::CancelConnect);
    }

    /// Online state of the saved devices, as last reported by the server; `None` while
    /// unknown. Asks again in the background (the answer comes as `UiEvent::Presence`).
    pub fn presence(&self) -> Option<HashMap<String, bool>> {
        let _ = self.commands.send(Command::RefreshPresence);
        self.shared.presence.lock().unwrap().clone()
    }

    /// Devices of this app currently seen on the local network.
    pub fn lan_peers(&self) -> Vec<LanPeerView> {
        let names = self.shared.store.lan_names();
        let mut peers: Vec<LanPeerView> = self
            .shared
            .lan
            .lock()
            .unwrap()
            .as_ref()
            .map(|d| {
                d.peers()
                    .into_iter()
                    .map(|p| LanPeerView {
                        alias: names.get(p.id.as_str()).cloned(),
                        id: p.id.to_string(),
                        host: p.name,
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Named devices first, then by name.
        peers.sort_by_key(|p| {
            (
                p.alias.is_none(),
                p.alias
                    .clone()
                    .unwrap_or_else(|| p.host.clone())
                    .to_lowercase(),
            )
        });
        peers
    }

    /// Names a LAN device on this computer (empty name: back to its computer name).
    pub fn set_lan_name(&self, id: &str, name: &str) -> Result<Vec<LanPeerView>, String> {
        let id: String = id.chars().filter(|c| !c.is_whitespace()).collect();
        let name = name.trim();
        if name.chars().count() > 40 {
            return Err("nome troppo lungo (massimo 40 caratteri)".into());
        }
        self.shared
            .store
            .set_lan_name(&id, name)
            .map_err(|e| format!("impossibile salvare: {e}"))?;
        Ok(self.lan_peers())
    }

    /// Windows: the user declined the admin-windows agent, so startup must not re-ask.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn uac_agent_declined(&self) -> bool {
        self.shared.store.uac_agent_declined()
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_uac_agent_declined(&self, declined: bool) {
        let _ = self.shared.store.set_uac_agent_declined(declined);
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn service_update_declined(&self) -> Option<u32> {
        self.shared.store.service_update_declined()
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_service_update_declined(&self, revision: u32) {
        let _ = self.shared.store.set_service_update_declined(revision);
    }

    pub fn devices(&self) -> Vec<DeviceView> {
        self.shared
            .store
            .devices()
            .into_iter()
            .map(|d| DeviceView {
                id: d.id.parse::<PeerId>().map_or(d.id, |id| id.to_string()),
                name: d.name,
                group: d.group,
            })
            .collect()
    }

    /// The folders of "my devices" (ADR 0052).
    pub fn groups(&self) -> Vec<DeviceGroup> {
        self.shared.store.groups()
    }

    pub fn store(&self) -> &Store {
        &self.shared.store
    }

    pub fn remove_device(&self, id: &str) -> Result<(), String> {
        let id: String = id.chars().filter(|c| !c.is_whitespace()).collect();
        self.shared
            .store
            .remove_device(&id)
            .map_err(|e| format!("impossibile rimuovere il dispositivo: {e}"))
    }

    /// Enables unattended access with `password`, or disables it with `None`.
    pub fn set_personal_password(&self, password: Option<&str>) -> Result<Status, String> {
        let secret = match password {
            Some(password) => {
                transport::validate_personal_password(password)?;
                // The secret is bound to this device's id, known once registered.
                let id = self
                    .status()
                    .id
                    .ok_or("attendi la connessione al server, poi riprova")?;
                let id: PeerId = id.parse()?;
                Some(transport::derive_personal_secret(password, id.as_str()))
            }
            None => None,
        };
        self.shared
            .store
            .set_personal_secret(secret.as_deref())
            .map_err(|e| format!("impossibile salvare: {e}"))?;
        let enabled = secret.is_some();
        *self.shared.personal.lock().unwrap() = secret;
        // Whoever got in with the previous personal password loses access now.
        let ended: Vec<SessionId> = self.shared.unattended.lock().unwrap().drain().collect();
        let hosting = self.shared.hosting.lock().unwrap();
        for session in &ended {
            if let Some(host) = hosting.get(session) {
                let _ = host.commands.send(HostCommand::Stop);
            }
        }
        drop(hosting);
        if !ended.is_empty() {
            log(
                &self.app,
                "info",
                "password personale cambiata: sessioni senza conferma terminate",
            );
        }
        let status = {
            let mut status = self.shared.status.lock().unwrap();
            status.unattended = enabled;
            status.clone()
        };
        emit(&self.app, UiEvent::Status(status.clone()));
        Ok(status)
    }

    pub fn new_password(&self) -> Status {
        self.shared.rotate_password(&self.app)
    }

    /// Delivers the local user's decision for a pending incoming connection.
    pub fn respond(&self, session: SessionId, accept: bool) {
        if let Some(tx) = self.shared.approvals.lock().unwrap().remove(&session) {
            let _ = tx.send(accept);
        }
    }

    /// The viewer screen is ready: start delivering frames (beginning with a keyframe).
    /// The viewer window is ready: frames start flowing and the events it missed are
    /// returned. `None` if the session is already over.
    pub fn attach_view(
        &self,
        session: SessionId,
        frames: Channel<InvokeResponseBody>,
    ) -> Option<Vec<UiEvent>> {
        let mut viewers = self.shared.viewers.lock().unwrap();
        let viewer = viewers.get_mut(&session)?;
        viewer.frames = Some(frames);
        viewer.in_flight = 0;
        viewer.resyncing = false;
        let _ = viewer.commands.send(ViewerCommand::RequestKeyframe);
        Some(std::mem::take(&mut viewer.backlog))
    }

    /// Turns clipboard sharing on or off for a viewer session.
    pub fn set_clipboard(&self, session: SessionId, enabled: bool) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::Clipboard(enabled));
        }
    }

    /// Sends a chat message on a session we view (viewer window) or share (main window or
    /// floating chat, named by `window`).
    pub fn send_chat(
        &self,
        app: &AppHandle,
        session: SessionId,
        text: String,
        window: String,
    ) -> bool {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            return viewer.commands.send(ViewerCommand::Chat(text)).is_ok();
        }
        let sent = self
            .shared
            .hosting
            .lock()
            .unwrap()
            .get(&session)
            .is_some_and(|host| host.commands.send(HostCommand::Chat(text.clone())).is_ok());
        if sent {
            self.shared.host_chat_line(session, true, &text);
            emit(
                app,
                UiEvent::HostChatSent {
                    session,
                    text,
                    window,
                },
            );
        }
        sent
    }

    pub fn host_chat_history(&self, session: SessionId) -> Vec<ChatLine> {
        self.shared
            .host_chats
            .lock()
            .unwrap()
            .get(&session)
            .cloned()
            .unwrap_or_default()
    }

    pub fn frames_consumed(&self, session: SessionId, count: u32) {
        self.shared.frames_consumed(session, count);
    }

    pub fn request_keyframe(&self, session: SessionId) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::RequestKeyframe);
        }
    }

    pub fn send_input(&self, session: SessionId, event: protocol::InputEvent) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::Input(event));
        }
    }

    pub fn display_name(&self) -> Option<String> {
        self.shared.display_name.lock().unwrap().clone()
    }

    /// Sets (empty: removes) our user name; returns it as partners will see it.
    pub fn set_display_name(&self, name: &str) -> Option<String> {
        let name = transport::handshake::clean_name(name);
        // Quick Support keeps it for this run only (it writes no files).
        if let Err(e) = self.shared.store.set_display_name(name.as_deref()) {
            tracing::debug!("user name not saved: {e}");
        }
        *self.shared.display_name.lock().unwrap() = name.clone();
        name
    }

    pub fn remote_only(&self) -> bool {
        remote_only(&self.shared.store)
    }

    /// On Windows with the service installed it is a setting of the computer, changed with
    /// the administrator's permission (UAC).
    pub async fn set_remote_only(&self, enabled: bool) -> Result<bool, String> {
        #[cfg(windows)]
        if agent::windows::is_service_installed(crate::service_name()) {
            let arg = if enabled { "on" } else { "off" };
            let accepted = tauri::async_runtime::spawn_blocking(move || {
                agent::windows::run_self_elevated(&["--set-remote-only", arg])
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("{e:#}"))?;
            if !accepted {
                return Err("permesso di amministratore negato".into());
            }
            if agent::windows::remote_only_owner(crate::service_name()).is_some() != enabled {
                return Err("impossibile cambiare l'impostazione del computer".into());
            }
        }
        self.shared
            .store
            .set_remote_only(enabled)
            .map_err(|e| format!("impossibile salvare l'impostazione: {e}"))?;
        tracing::info!(enabled, "remote-only computer");
        Ok(enabled)
    }

    /// macOS: the sizes the virtual display of a Mac used only remotely can have (none
    /// elsewhere) and the one fixed in the preferences (`None`: it follows the viewer).
    pub fn virtual_size(&self) -> VirtualSize {
        VirtualSize {
            sizes: stream::virtual_sizes().to_vec(),
            fixed: self.shared.store.virtual_size(),
        }
    }

    pub fn set_virtual_size(&self, size: Option<(u32, u32)>) -> Result<VirtualSize, String> {
        if size.is_some_and(|s| !stream::virtual_sizes().contains(&s)) {
            return Err("risoluzione non disponibile".into());
        }
        self.shared
            .store
            .set_virtual_size(size)
            .map_err(|e| format!("impossibile salvare l'impostazione: {e}"))?;
        tracing::info!(?size, "virtual display size");
        // The sessions sharing the virtual display take it now (ADR 0079).
        for host in self.shared.hosting.lock().unwrap().values() {
            let _ = host.commands.send(HostCommand::VirtualSize(size));
        }
        Ok(self.virtual_size())
    }

    pub fn host_permissions(&self) -> HostPermissions {
        self.shared.store.host_permissions()
    }

    /// Applies to the sessions that start from now on.
    pub fn set_host_permissions(
        &self,
        allowed: HostPermissions,
    ) -> Result<HostPermissions, String> {
        self.shared
            .store
            .set_host_permissions(allowed)
            .map_err(|e| format!("impossibile salvare l'impostazione: {e}"))?;
        tracing::info!(?allowed, "host permissions");
        Ok(allowed)
    }

    pub fn match_resolution(&self, session: SessionId, width: u32, height: u32, scale: f32) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::MatchResolution {
                width,
                height,
                scale,
            });
        }
    }

    pub fn set_resolution(&self, session: SessionId, width: u32, height: u32, scale: u32) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::SetResolution {
                width,
                height,
                scale,
            });
        }
    }

    /// The person at this computer takes its own resolution back from a session we share.
    pub fn restore_resolution(&self, session: SessionId) {
        if let Some(host) = self.shared.hosting.lock().unwrap().get(&session) {
            let _ = host.commands.send(HostCommand::RestoreResolution);
        }
    }

    pub fn set_block_input(&self, session: SessionId, enabled: bool) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::BlockInput(enabled));
        }
    }

    /// Stops the clipboard file transfer of a session we view or share.
    pub fn cancel_transfer(&self, session: SessionId) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::CancelTransfer);
        } else if let Some(host) = self.shared.hosting.lock().unwrap().get(&session) {
            let _ = host.commands.send(HostCommand::CancelTransfer);
        }
    }

    pub fn set_audio_volume(&self, session: SessionId, volume: f32) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::Volume(volume));
        }
    }

    pub fn set_audio(&self, session: SessionId, enabled: bool) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::Audio(enabled));
        }
    }

    pub fn set_high_resolution(&self, session: SessionId, enabled: bool) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::HighResolution(enabled));
        }
    }

    pub fn select_display(&self, session: SessionId, id: u32) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::SelectDisplay(id));
        }
    }

    /// The session in which we already view `target`, if any.
    pub fn viewing(&self, target: &PeerId) -> Option<SessionId> {
        self.drop_stale_views();
        let viewers = self.shared.viewers.lock().unwrap();
        viewers
            .iter()
            .find(|(_, v)| &v.partner == target)
            .map(|(session, _)| *session)
    }

    /// True while we view or share this session.
    pub fn is_session_active(&self, session: SessionId) -> bool {
        self.shared.viewers.lock().unwrap().contains_key(&session)
            || self.shared.hosting.lock().unwrap().contains_key(&session)
    }

    pub fn close_view(&self, session: SessionId) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::Stop);
        }
        self.drop_stale_views();
    }

    /// The connection of a session we view broke: it ends as lost (we may connect again).
    fn lose_view(&self, session: SessionId) {
        if let Some(viewer) = self.shared.viewers.lock().unwrap().get(&session) {
            let _ = viewer.commands.send(ViewerCommand::Lost);
        }
        self.drop_stale_views();
    }

    /// Forgets viewed sessions whose task is gone without cleaning up (it can no longer
    /// receive commands), and closes their windows: otherwise the device looked still
    /// connected and a new connection to it only showed the dead window.
    fn drop_stale_views(&self) {
        let stale: Vec<SessionId> = {
            let mut viewers = self.shared.viewers.lock().unwrap();
            let stale: Vec<SessionId> = viewers
                .iter()
                .filter(|(_, v)| v.commands.is_closed())
                .map(|(session, _)| *session)
                .collect();
            for session in &stale {
                viewers.remove(session);
            }
            stale
        };
        for session in stale {
            tracing::warn!(session, "viewer session ended without cleanup, closing it");
            emit(
                &self.app,
                UiEvent::ViewClosed {
                    session,
                    reason: "connessione persa".into(),
                    updating: false,
                    reconnect: false,
                    duration_secs: 0,
                },
            );
        }
    }

    /// Before quitting to install an update: every partner controlling this computer is told
    /// (its viewer closes) and the sessions end. Waits for them, a few seconds at most.
    pub async fn end_hosting_for_update(&self) {
        let sessions: Vec<SessionId> = {
            let hosting = self.shared.hosting.lock().unwrap();
            for host in hosting.values() {
                let _ = host.commands.send(HostCommand::Updating);
            }
            hosting.keys().copied().collect()
        };
        if sessions.is_empty() {
            return;
        }
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            while sessions
                .iter()
                .any(|s| self.shared.hosting.lock().unwrap().contains_key(s))
            {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await;
    }

    /// Windows is ending this user's session (logoff, or shutdown/restart): every partner is
    /// told to connect again (the pre-login host takes over, or the app once the computer
    /// is back), at once rather than after the silence timeout. Waits a moment at most.
    #[cfg(windows)]
    pub async fn end_hosting_for_session_end(&self) {
        let reason = "logout o riavvio di Windows";
        let sessions: Vec<SessionId> = {
            let hosting = self.shared.hosting.lock().unwrap();
            for host in hosting.values() {
                let _ = host.commands.send(HostCommand::End {
                    reason: reason.into(),
                    reconnect: true,
                });
            }
            hosting.keys().copied().collect()
        };
        let _ = tokio::time::timeout(Duration::from_secs(2), async {
            while sessions
                .iter()
                .any(|s| self.shared.hosting.lock().unwrap().contains_key(s))
            {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await;
    }

    pub fn stop_hosting(&self, session: SessionId) {
        if let Some(host) = self.shared.hosting.lock().unwrap().get(&session) {
            let _ = host.commands.send(HostCommand::Stop);
        }
    }

    /// The partner's file manager, for a session we view.
    pub fn file_manager(&self, session: SessionId) -> Result<Arc<stream::fs::FsClient>, String> {
        let viewers = self.shared.viewers.lock().unwrap();
        let viewer = viewers.get(&session).ok_or("sessione terminata")?;
        viewer.fs.clone().ok_or_else(|| {
            "il computer controllato non permette ancora il trasferimento file: aggiorna la sua \
             app alla versione 1.8.1 o successiva"
                .into()
        })
    }

    /// Starts a copy between this computer and the partner (`upload`: from here to there);
    /// returns its number, for `FsProgress`/`FsDone` and to cancel it.
    pub fn copy_files(
        &self,
        session: SessionId,
        upload: bool,
        paths: Vec<String>,
        dest: String,
        replace: bool,
    ) -> Result<u32, String> {
        if paths.is_empty() {
            return Err("seleziona almeno un file o una cartella".into());
        }
        let client = self.file_manager(session)?;
        let req = client.new_request();
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            let (progress_tx, mut progress) = mpsc::unbounded_channel();
            let forward = tokio::spawn({
                let app = app.clone();
                async move {
                    while let Some(p) = progress.recv().await {
                        let p: stream::files::TransferProgress = p;
                        if !p.finished {
                            emit(
                                &app,
                                UiEvent::FsProgress {
                                    session,
                                    req,
                                    sending: p.sending,
                                    done: p.done,
                                    total: p.total,
                                    bytes_per_sec: p.bytes_per_sec,
                                },
                            );
                        }
                    }
                }
            });
            let result = if upload {
                let paths = paths.into_iter().map(PathBuf::from).collect();
                client
                    .upload(req, paths, dest, replace, Some(progress_tx))
                    .await
            } else {
                client
                    .download(req, paths, PathBuf::from(dest), replace, Some(progress_tx))
                    .await
            };
            forward.abort();
            if let Err(e) = &result {
                tracing::warn!(session, req, upload, "file copy failed: {e}");
            }
            let (names, error) = match result {
                Ok(names) => (names, None),
                Err(e) => (Vec::new(), Some(e)),
            };
            emit(
                &app,
                UiEvent::FsDone {
                    session,
                    req,
                    upload,
                    names,
                    error,
                },
            );
        });
        Ok(req)
    }

    /// Ends whatever is left of a session: viewing or sharing, the connection, and (through
    /// the server) the partner's side. Safe to call when it already ended.
    pub fn end_session(&self, session: SessionId) {
        self.close_view(session);
        self.stop_hosting(session);
        let _ = self.commands.send(Command::EndSession(session));
    }
}

struct Ctx {
    app: AppHandle,
    device_key: String,
    shared: Arc<Shared>,
    /// Back into the service loop (a failed LAN attempt retries through the server).
    commands: UnboundedSender<Command>,
}

impl Ctx {
    fn log(&self, level: &'static str, message: impl Into<String>) {
        log(&self.app, level, message);
    }

    fn set_status(&self, link: Link, id: Option<String>, error: Option<String>) {
        let status = {
            let mut status = self.shared.status.lock().unwrap();
            status.link = link;
            status.id = id;
            status.error = error.map(|e| crate::privacy::redact(&e));
            status.clone()
        };
        emit(&self.app, UiEvent::Status(status));
    }
}

fn emit(app: &AppHandle, event: UiEvent) {
    crate::cli::publish(&event);
    let _ = app.emit("service", event);
}

fn log(app: &AppHandle, level: &'static str, message: impl Into<String>) {
    let message = message.into();
    tracing::info!("[{level}] {message}");
    // Never show server addresses in the UI (the app may be distributed).
    let message = crate::privacy::redact(&message);
    emit(app, UiEvent::Log { level, message });
}

fn load_or_create_key(path: &std::path::Path) -> anyhow::Result<String> {
    if let Ok(key) = std::fs::read_to_string(path) {
        // Keys written before 1.2.0 were readable by the other users of the computer.
        crate::store::restrict_permissions(path);
        return Ok(key.trim().to_owned());
    }
    let key = new_device_key();
    std::io::Write::write_all(&mut crate::store::private_file(path)?, key.as_bytes())?;
    Ok(key)
}

fn new_device_key() -> String {
    use rand::RngExt;
    let bytes: [u8; 32] = rand::rng().random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

async fn run(ctx: Ctx, mut commands: UnboundedReceiver<Command>) {
    // Sessions outlive signaling connections: once WebRTC is up, the server is no longer
    // needed, so a dropped/reconnected signaling socket must not end a remote session.
    let (internal_tx, mut internal) = mpsc::unbounded_channel::<Internal>();
    let mut sessions = Sessions {
        active: HashMap::new(),
        pending_connects: HashMap::new(),
        internal: internal_tx.clone(),
    };

    // LAN: listen for direct connections and, once our id is known, advertise + browse.
    // Works with or without the server, so it is set up before the server loop.
    let lan_port = match transport::lan::listen().await {
        Ok((port, mut incoming)) => {
            let internal = internal_tx.clone();
            tauri::async_runtime::spawn(async move {
                while let Some(session) = incoming.recv().await {
                    let _ = internal.send(Internal::LanIncoming(session));
                }
            });
            Some(port)
        }
        Err(e) => {
            tracing::warn!("LAN listener unavailable: {e:#}");
            None
        }
    };
    if let (Some(port), Some(id)) = (lan_port, ctx.shared.store.cached_id()) {
        start_lan_discovery(&ctx, &id, port);
    }

    loop {
        if ctx.shared.retired.load(Ordering::Relaxed) {
            return retire(&ctx, &mut sessions, &mut commands, &mut internal).await;
        }
        ctx.set_status(Link::Connecting, None, None);
        let attempt = tokio::time::timeout(
            CONNECT_TIMEOUT,
            SignalingClient::connect(SERVER, &ctx.device_key),
        )
        .await;
        let error = match attempt {
            Ok(Ok(client)) => {
                let id = client.id.to_string();
                ctx.set_status(Link::Online, Some(id.clone()), None);
                ctx.log("info", format!("registrato come {}", client.id));
                // Remember the id and (re)start LAN discovery with it.
                // A different id than the one advertised (e.g. new server): re-advertise.
                let previous = ctx.shared.store.cached_id();
                let changed = previous.as_deref() != Some(id.as_str());
                if changed {
                    let _ = ctx.shared.store.set_cached_id(&id);
                }
                // The personal password is bound to the device id: after an id change (e.g.
                // a new signaling server) the stored secret can never match again.
                // No previous id at all means the secret predates this server too (ids were
                // only cached from 0.11): it can never match either.
                if changed && ctx.shared.personal.lock().unwrap().is_some() {
                    let _ = ctx.shared.store.set_personal_secret(None);
                    *ctx.shared.personal.lock().unwrap() = None;
                    let status = {
                        let mut status = ctx.shared.status.lock().unwrap();
                        status.unattended = false;
                        status.clone()
                    };
                    emit(&ctx.app, UiEvent::Status(status));
                    ctx.log(
                        "warn",
                        "il codice di questo PC è cambiato: imposta di nuovo la password personale",
                    );
                }
                if let Some(port) = lan_port
                    && (changed || ctx.shared.lan.lock().unwrap().is_none())
                {
                    // Drop the old advertisement first (its Drop unregisters it).
                    ctx.shared.lan.lock().unwrap().take();
                    start_lan_discovery(&ctx, &id, port);
                }
                online(&ctx, client, &mut commands, &mut sessions, &mut internal).await
            }
            Ok(Err(e)) => {
                tracing::warn!("signaling connection failed: {e:#}");
                crate::privacy::connect_error(&e)
            }
            Err(_) => "timeout di connessione al server".into(),
        };
        if ctx.shared.retired.load(Ordering::Relaxed) {
            continue;
        }
        ctx.set_status(Link::Offline, None, Some(error.clone()));
        ctx.log("warn", format!("offline: {error}"));

        let retry = tokio::time::sleep(RETRY_DELAY);
        tokio::pin!(retry);
        loop {
            tokio::select! {
                _ = &mut retry => break,
                cmd = commands.recv() => match cmd {
                    Some(Command::Connect { .. }) if crate::QUICK => {
                        ctx.log("error", "Quick access non permette di controllare altri dispositivi");
                    }
                    // The server is down, but a LAN peer may still be reachable directly.
                    Some(Command::Connect { target, credential }) => {
                        if !try_lan_connect(&ctx, &target, &credential) {
                            ctx.log("error", "non raggiungibile in rete locale e server non connesso");
                            cancel_connecting(&ctx);
                        }
                    }
                    Some(Command::ConnectViaServer { .. }) => {
                        ctx.log("error", "non raggiungibile in rete locale e server non connesso");
                        cancel_connecting(&ctx);
                    }
                    Some(Command::CancelConnect) => cancel_connecting(&ctx),
                    Some(Command::RefreshPresence) => {}
                    Some(Command::EndSession(session)) => {
                        handle_internal(&ctx, &mut sessions, Internal::SessionDone(session)).await;
                    }
                    Some(Command::Retire) => {
                        ctx.shared.retired.store(true, Ordering::Relaxed);
                        break;
                    }
                    None => return,
                },
                Some(msg) = internal.recv() => handle_internal(&ctx, &mut sessions, msg).await,
            }
        }
    }
}

/// Host before login, once its user logged on: starts the user's app in their session if
/// it did not start at logon, and waits (at most 30 s) for it.
async fn user_app_started() -> bool {
    #[cfg(windows)]
    if let Some(dir) = crate::logon_host_dir() {
        // Not started at logon: start it now, in the background, for the partner to reach.
        let started = tauri::async_runtime::spawn_blocking(move || {
            agent::windows::start_owner_app(dir, crate::HIDDEN_ARG)
        })
        .await;
        if let Ok(Err(e)) = started {
            tracing::warn!("cannot start the user's app: {e:#}");
        }
    }
    #[cfg(windows)]
    for _ in 0..30 {
        let running = tauri::async_runtime::spawn_blocking(|| {
            agent::windows::running_for_a_user(crate::APP_EXE)
        })
        .await
        .unwrap_or(false);
        if running {
            return true;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    false
}

/// Host before login: tells the service loop once someone has logged on (ADR 0056).
fn watch_logon(commands: UnboundedSender<Command>) {
    #[cfg(windows)]
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let logged_on = tauri::async_runtime::spawn_blocking(agent::windows::user_logged_on)
                .await
                .unwrap_or(false);
            if logged_on {
                tracing::info!("a user logged on: handing over to their app");
                let _ = commands.send(Command::Retire);
                return;
            }
        }
    });
    #[cfg(not(windows))]
    let _ = commands;
}

/// Host before login, after a user logged on: off the server and the local network (the
/// user's app has the id now). The sessions open on the login screen go on if the user
/// who logged on is the one whose id and password this host has (typically the partner
/// typed that user's Windows password); anyone else logging on ends them, or the partner
/// would watch someone else's desktop. Then the process exits once they are over.
async fn retire(
    ctx: &Ctx,
    sessions: &mut Sessions,
    commands: &mut UnboundedReceiver<Command>,
    internal: &mut UnboundedReceiver<Internal>,
) {
    ctx.shared.lan.lock().unwrap().take();
    let open = ctx.shared.hosting.lock().unwrap().len();
    tracing::info!(open, "host before login: retired");
    #[cfg(windows)]
    let owner = crate::logon_host_dir().is_some_and(agent::windows::only_owner_logged_on);
    #[cfg(not(windows))]
    let owner = false;
    // The partner connects again by itself to the user's app, which has the clipboard and
    // the file manager this SYSTEM process may not offer; but only once that app runs
    // (started here if not at logon). Without it the partner would find the computer
    // offline: the session then goes on here, as before 2.1.
    let handover = owner && open > 0 && user_app_started().await;
    if owner && !handover && open > 0 {
        log(
            &ctx.app,
            "warn",
            "accesso a Windows effettuato, ma l'app dell'utente non è partita: la sessione \
             continua senza appunti e trasferimento file",
        );
    }
    if !owner || handover {
        for host in ctx.shared.hosting.lock().unwrap().values() {
            let _ = host.commands.send(if owner {
                HostCommand::End {
                    reason: "accesso a Windows effettuato".into(),
                    reconnect: true,
                }
            } else {
                HostCommand::End {
                    reason: "un altro utente ha effettuato l'accesso a Windows: collegati di \
                             nuovo"
                        .into(),
                    reconnect: false,
                }
            });
        }
    }
    let mut check = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            _ = check.tick() => {
                if ctx.shared.hosting.lock().unwrap().is_empty() && sessions.active.is_empty() {
                    tracing::info!("host before login: no session left, exiting");
                    ctx.app.exit(0);
                    return;
                }
            }
            cmd = commands.recv() => match cmd {
                Some(Command::EndSession(session)) => {
                    handle_internal(ctx, sessions, Internal::SessionDone(session)).await;
                }
                Some(_) => {}
                None => return,
            },
            Some(msg) = internal.recv() => match msg {
                // Nobody may connect to it any more.
                Internal::LanIncoming(_) => {}
                msg => handle_internal(ctx, sessions, msg).await,
            },
        }
    }
}

/// Cancels all connections still being set up (the "Annulla" button / failure cleanup).
fn cancel_connecting(ctx: &Ctx) {
    give_up_reconnect(&ctx.app, &ctx.shared);
    let cancelled: Vec<_> = ctx.shared.connecting.lock().unwrap().drain().collect();
    for (_, cancel) in cancelled {
        let _ = cancel.send("connessione annullata".into());
    }
}

/// Handles an internal event (a finished session, or an incoming LAN connection).
async fn handle_internal(ctx: &Ctx, sessions: &mut Sessions, msg: Internal) {
    match msg {
        Internal::SessionDone(session) => {
            if let Some(peer) = sessions.active.remove(&session) {
                peer.close().await;
            }
        }
        Internal::LanIncoming(lan) => lan_serve(ctx, lan),
    }
}

struct Sessions {
    active: HashMap<SessionId, PeerSession>,
    /// Credentials of connections waiting for the server to create the session.
    pending_connects: HashMap<PeerId, Credential>,
    internal: UnboundedSender<Internal>,
}

/// Serves one signaling connection. Returns the reason it ended.
async fn online(
    ctx: &Ctx,
    mut client: SignalingClient,
    commands: &mut UnboundedReceiver<Command>,
    sessions: &mut Sessions,
    internal: &mut UnboundedReceiver<Internal>,
) -> String {
    let mut presence = Presence::new(&client);
    let mut presence_tick = tokio::time::interval(Presence::STEP);
    let reason = loop {
        tokio::select! {
            _ = presence_tick.tick() => presence.ask(ctx, &client, false),
            msg = client.recv() => {
                let Some(msg) = msg else { break "connessione al server persa".to_owned() };
                if let ServerMessage::Error { code: ErrorCode::Replaced, .. } = msg {
                    // Before login, the user's app registering with the same id means
                    // someone logged on: hand over instead of taking the id back.
                    if crate::logon_host() {
                        ctx.shared.retired.store(true, Ordering::Relaxed);
                        break "l'app dell'utente ha preso il posto dell'host prima dell'accesso".to_owned();
                    }
                    break "questo ID è stato collegato da un'altra installazione".to_owned();
                }
                if let ServerMessage::Presence { online } = msg {
                    presence.answer(ctx, &online);
                    continue;
                }
                handle_server_message(ctx, &client, sessions, msg).await;
            }
            cmd = commands.recv() => match cmd {
                // Quick access only shares this screen (the UI offers no way to connect).
                Some(Command::Connect { .. }) if crate::QUICK => {
                    ctx.log("error", "Quick access non permette di controllare altri dispositivi");
                }
                Some(Command::Connect { target, credential }) => {
                    // Same network: connect directly, no server. Otherwise go through it.
                    if try_lan_connect(ctx, &target, &credential) {
                        ctx.log("info", format!("connessione a {target} in rete locale..."));
                    } else {
                        ctx.log("info", format!("connessione a {target}..."));
                        sessions.pending_connects.insert(target.clone(), credential);
                        client.send(ClientMessage::Connect { target });
                    }
                }
                Some(Command::ConnectViaServer { target, credential }) => {
                    ctx.log("info", format!("connessione a {target} tramite server..."));
                    sessions.pending_connects.insert(target.clone(), credential);
                    client.send(ClientMessage::Connect { target });
                }
                Some(Command::CancelConnect) => {
                    sessions.pending_connects.clear();
                    let cancelled: Vec<_> = ctx.shared.connecting.lock().unwrap().drain().collect();
                    for (_, cancel) in cancelled {
                        let _ = cancel.send("connessione annullata".into());
                    }
                    ctx.log("error", "connessione annullata");
                }
                Some(Command::RefreshPresence) => presence.ask(ctx, &client, true),
                // Same as a session that finished: close the connection, tell the server.
                Some(Command::EndSession(session)) => {
                    handle_internal(ctx, sessions, Internal::SessionDone(session)).await;
                }
                Some(Command::Retire) => {
                    ctx.shared.retired.store(true, Ordering::Relaxed);
                    break "accesso a Windows: subentra l'app dell'utente".to_owned();
                }
                None => break "chiusura".to_owned(),
            },
            Some(msg) = internal.recv() => handle_internal(ctx, sessions, msg).await,
        }
    };

    // Connections requested on this server connection will never get their session.
    sessions.pending_connects.clear();
    set_presence(ctx, None);
    reason
}

/// Asks the server which saved devices are online (servers that support it), 20 at a
/// time: longer lists are asked in turns, one group every `STEP`.
struct Presence {
    supported: bool,
    last: Option<Instant>,
    /// When the current round over the whole list started.
    round_started: Option<Instant>,
    /// Next group of the list to ask about (0: a new round).
    next: usize,
    /// The group last asked about, waiting for the answer.
    asked: Vec<PeerId>,
}

impl Presence {
    /// Least time between two asks: a margin over the server's limit, so network delays
    /// never make two asks look closer.
    const STEP: Duration = Duration::from_secs(signaling_proto::PRESENCE_INTERVAL_SECS + 2);
    /// A new round over the whole list at most this often.
    const ROUND: Duration = Duration::from_secs(30);

    fn new(client: &SignalingClient) -> Self {
        Self {
            supported: client
                .features
                .iter()
                .any(|f| f == signaling_proto::FEATURE_PRESENCE),
            last: None,
            round_started: None,
            next: 0,
            asked: Vec::new(),
        }
    }

    /// Asks about the next group. `now`: the list was just shown or changed, so start a
    /// new round right away (as soon as the server allows).
    fn ask(&mut self, ctx: &Ctx, client: &SignalingClient, now: bool) {
        if !self.supported || self.last.is_some_and(|t| t.elapsed() < Self::STEP) {
            return;
        }
        let ids: Vec<PeerId> = ctx
            .shared
            .store
            .devices()
            .into_iter()
            .filter_map(|d| d.id.parse().ok())
            .collect();
        let groups: Vec<&[PeerId]> = ids.chunks(signaling_proto::MAX_PRESENCE_IDS).collect();
        let round_age = self.round_started.map(|t| t.elapsed());
        let Some((index, next)) = next_group(groups.len(), self.next, round_age, now) else {
            return;
        };
        if index == 0 {
            self.round_started = Some(Instant::now());
        }
        self.next = next;
        let group = groups[index];
        self.asked = group.to_vec();
        self.last = Some(Instant::now());
        client.send(ClientMessage::Presence {
            ids: self.asked.clone(),
        });
    }

    /// The server's answer for the group last asked about.
    fn answer(&mut self, ctx: &Ctx, online: &[PeerId]) {
        let devices = {
            let mut presence = ctx.shared.presence.lock().unwrap();
            let devices = presence.get_or_insert_with(HashMap::new);
            for id in self.asked.drain(..) {
                let on = online.contains(&id);
                devices.insert(id.as_str().to_owned(), on);
            }
            devices.clone()
        };
        emit(
            &ctx.app,
            UiEvent::Presence {
                devices: Some(devices),
            },
        );
    }
}

/// Which group of the saved devices to ask about, and the one after it: `groups` groups,
/// `next` the planned one, `round_age` since the current round started; `now` starts a new
/// round at once. `None`: nothing to ask yet (empty list, or a round done less than
/// `Presence::ROUND` ago).
fn next_group(
    groups: usize,
    next: usize,
    round_age: Option<Duration>,
    now: bool,
) -> Option<(usize, usize)> {
    if groups == 0 {
        return None;
    }
    // The list may have shrunk since: start over.
    let index = if now || next >= groups { 0 } else { next };
    if index == 0 && !now && round_age.is_some_and(|age| age < Presence::ROUND) {
        return None;
    }
    Some((index, (index + 1) % groups))
}

fn set_presence(ctx: &Ctx, devices: Option<HashMap<String, bool>>) {
    *ctx.shared.presence.lock().unwrap() = devices.clone();
    emit(&ctx.app, UiEvent::Presence { devices });
}

async fn handle_server_message(
    ctx: &Ctx,
    client: &SignalingClient,
    sessions: &mut Sessions,
    msg: ServerMessage,
) {
    match msg {
        ServerMessage::IncomingSession {
            session,
            from,
            ice_servers,
        } => {
            match PeerSession::start(
                Role::Answerer,
                session,
                session_ice(&ice_servers, client),
                false,
                client.sender(),
            )
            .await
            {
                Ok(mut peer) => {
                    watch_state(&ctx.app, &peer, session);
                    let channels = peer.take_data_channels().expect("fresh session");
                    let video = peer.video_sender().expect("answerer has a video track");
                    let (app, shared, info) = (ctx.app.clone(), ctx.shared.clone(), peer.info());
                    let internal = sessions.internal.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Some(channels) = host_channels(channels).await {
                            serve_partner(&app, &shared, session, from, info, channels, video)
                                .await;
                        }
                        let _ = internal.send(Internal::SessionDone(session));
                    });
                    sessions.active.insert(session, peer);
                }
                Err(e) => ctx.log("error", format!("sessione in arrivo fallita: {e:#}")),
            }
        }
        ServerMessage::SessionCreated {
            session,
            peer: partner,
            ice_servers,
        } => {
            let Some(credential) = sessions.pending_connects.remove(&partner) else {
                tracing::warn!(session, "session created without pending connect");
                client.send(ClientMessage::Leave { session });
                return;
            };
            match PeerSession::start(
                Role::Offerer,
                session,
                session_ice(&ice_servers, client),
                false,
                client.sender(),
            )
            .await
            {
                Ok(mut peer) => {
                    watch_state(&ctx.app, &peer, session);
                    let channels = peer.take_data_channels().expect("fresh session");
                    let tracks = peer.take_video_tracks().expect("fresh session");
                    let (app, shared, info) = (ctx.app.clone(), ctx.shared.clone(), peer.info());
                    let internal = sessions.internal.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Some(channels) = transport::sort_channels(channels).await {
                            view_partner(
                                &app,
                                &shared,
                                session,
                                partner,
                                info,
                                channels,
                                tracks,
                                &credential,
                            )
                            .await;
                        }
                        let _ = internal.send(Internal::SessionDone(session));
                    });
                    sessions.active.insert(session, peer);
                }
                Err(e) => ctx.log("error", format!("avvio sessione fallito: {e:#}")),
            }
        }
        ServerMessage::Signal { session, payload } => {
            if let Some(peer) = sessions.active.get_mut(&session)
                && let Err(e) = peer.handle_signal(payload).await
            {
                tracing::warn!(session, "bad signal: {e:#}");
            }
        }
        ServerMessage::SessionClosed { session, reason } => {
            // The partner's link to the server dropped or was replaced (Cloudflare recycles
            // WebSockets every hour or so): an established session does not need the server,
            // and the partner's Bye, the closed channel or the 20 s liveness check end it if
            // the partner is really gone. Only an explicit leave ends it from here.
            let established = ctx.shared.viewers.lock().unwrap().contains_key(&session)
                || ctx.shared.hosting.lock().unwrap().contains_key(&session);
            if established && reason != "peer left" {
                tracing::info!(
                    session,
                    "server closed the session ({reason}), keeping the direct connection"
                );
                return;
            }
            // An outgoing session closed while still authenticating: stop waiting now.
            if let Some(cancel) = ctx.shared.connecting.lock().unwrap().remove(&session) {
                let _ = cancel.send("il partner ha chiuso la connessione".into());
            }
            ctx.shared.approvals.lock().unwrap().remove(&session);
            emit(&ctx.app, UiEvent::ApprovalClosed { session });
            if let Some(peer) = sessions.active.remove(&session) {
                peer.shutdown().await;
                tracing::info!(session, "session closed by server: {reason}");
            }
            // Closing the connection ourselves raises no state event: end the viewer window /
            // the sharing explicitly, or the picture would stay frozen with no end popup.
            if let Some(viewer) = ctx.shared.viewers.lock().unwrap().get(&session) {
                let _ = viewer.commands.send(ViewerCommand::Stop);
            }
            if let Some(host) = ctx.shared.hosting.lock().unwrap().get(&session) {
                let _ = host.commands.send(HostCommand::PartnerLeft);
            }
        }
        ServerMessage::Error { code, message } => {
            // A failed Connect never yields SessionCreated; forget its password.
            sessions.pending_connects.clear();
            // Connecting again: the device is still on its way back (or the app of the user
            // who just logged on is starting).
            let waiting =
                code == ErrorCode::PeerOffline && ctx.shared.reconnect.lock().unwrap().is_some();
            if waiting {
                reconnect_later(&ctx.app, &ctx.shared);
            } else {
                give_up_reconnect(&ctx.app, &ctx.shared);
                ctx.log("error", message);
            }
        }
        ServerMessage::Registered { .. } => {}
        // Answered in `online`, which knows what was asked.
        ServerMessage::Presence { .. } => {}
    }
}

/// ICE servers sent with the session (fresh TURN credentials), else those from registration.
fn session_ice<'a>(
    session: &'a [signaling_proto::IceServer],
    client: &'a SignalingClient,
) -> &'a [signaling_proto::IceServer] {
    if session.is_empty() {
        &client.ice_servers
    } else {
        session
    }
}

// ---- LAN mode (same network, no server) ---------------------------------------------

/// Starts advertising this device and browsing for peers on the LAN.
fn start_lan_discovery(ctx: &Ctx, id: &str, port: u16) {
    let Ok(id) = id.parse::<PeerId>() else { return };
    match transport::lan::LanDiscovery::start(&id, port) {
        Ok(discovery) => {
            *ctx.shared.lan.lock().unwrap() = Some(std::sync::Arc::new(discovery));
            emit(&ctx.app, UiEvent::LanPeers { peers: Vec::new() });
        }
        Err(e) => tracing::warn!("LAN discovery unavailable: {e:#}"),
    }
}

/// This device's id (from the server, or cached for offline LAN), if known.
fn own_id(shared: &Shared) -> Option<PeerId> {
    shared
        .status
        .lock()
        .unwrap()
        .id
        .as_deref()
        .or(shared.store.cached_id().as_deref())
        .and_then(|s| s.parse().ok())
}

/// If `target` is a peer on the local network, connects to it directly (no server) and
/// returns true. Otherwise returns false (caller falls back to the server).
fn try_lan_connect(ctx: &Ctx, target: &PeerId, credential: &Credential) -> bool {
    let addrs = {
        let lan = ctx.shared.lan.lock().unwrap();
        match lan.as_ref().and_then(|d| d.resolve(target)) {
            Some(addrs) => addrs,
            None => return false,
        }
    };
    let Some(id) = own_id(&ctx.shared) else {
        return false;
    };
    let (app, shared, commands, target, credential) = (
        ctx.app.clone(),
        ctx.shared.clone(),
        ctx.commands.clone(),
        target.clone(),
        credential.clone(),
    );
    tauri::async_runtime::spawn(async move {
        lan_view(app, shared, commands, &addrs, id, target, credential).await;
    });
    true
}

/// Viewer side of a LAN session: connect directly, run the WebRTC handshake over the LAN
/// link, then view the partner exactly as with the server. If the peer cannot be reached
/// directly (firewall, other subnet, macOS local network permission...), retries through
/// the server.
async fn lan_view(
    app: AppHandle,
    shared: std::sync::Arc<Shared>,
    commands: UnboundedSender<Command>,
    addrs: &[std::net::SocketAddr],
    own_id: PeerId,
    target: PeerId,
    credential: Credential,
) {
    let lan = match transport::lan::connect(addrs, &own_id, &target).await {
        Ok(lan) => lan,
        Err(e) => {
            log(
                &app,
                "warn",
                format!("rete locale non raggiungibile ({e:#}): provo tramite server"),
            );
            let _ = commands.send(Command::ConnectViaServer { target, credential });
            return;
        }
    };
    // No ICE servers: on the same LAN the host candidate is reached directly.
    match PeerSession::start(Role::Offerer, lan.session, &[], false, lan.signal).await {
        Ok(mut peer) => {
            watch_state(&app, &peer, lan.session);
            let tracks = peer.take_video_tracks().expect("fresh session");
            let channels = peer.take_data_channels().expect("fresh session");
            let info = peer.info();
            let body = {
                let (app, shared) = (app.clone(), shared.clone());
                tauri::async_runtime::spawn(async move {
                    if let Some(channels) = transport::sort_channels(channels).await {
                        view_partner(
                            &app,
                            &shared,
                            lan.session,
                            target,
                            info,
                            channels,
                            tracks,
                            &credential,
                        )
                        .await;
                    }
                })
            };
            pump_lan_signals(peer, lan.incoming, body).await;
        }
        Err(e) => log(
            &app,
            "error",
            format!("avvio sessione in rete locale fallito: {e:#}"),
        ),
    }
}

/// Host side of an incoming LAN session: run the handshake over the LAN link, then share
/// the screen exactly as with the server.
fn lan_serve(ctx: &Ctx, lan: transport::lan::LanSession) {
    let (app, shared) = (ctx.app.clone(), ctx.shared.clone());
    tauri::async_runtime::spawn(async move {
        let (session, from) = (lan.session, lan.peer.clone());
        match PeerSession::start(Role::Answerer, session, &[], false, lan.signal).await {
            Ok(mut peer) => {
                watch_state(&app, &peer, session);
                let video = peer.video_sender().expect("answerer has a video track");
                let channels = peer.take_data_channels().expect("fresh session");
                let info = peer.info();
                let body = {
                    let (app, shared) = (app.clone(), shared.clone());
                    tauri::async_runtime::spawn(async move {
                        if let Some(channels) = host_channels(channels).await {
                            serve_partner(&app, &shared, session, from, info, channels, video)
                                .await;
                        }
                    })
                };
                pump_lan_signals(peer, lan.incoming, body).await;
            }
            Err(e) => log(
                &app,
                "warn",
                format!("sessione in rete locale fallita: {e:#}"),
            ),
        }
    });
}

/// Drives trickle-ICE over the LAN link: feed every incoming payload to the session until
/// the body (view/serve) finishes, then close the session. The LAN link is only needed to
/// set the session up: if it drops (e.g. one computer slept), the session goes on, and its
/// own checks end it if the partner is really gone. Aborting the body there left a session
/// that looked open forever, and the device could not be connected to again.
async fn pump_lan_signals(
    mut peer: PeerSession,
    mut incoming: tokio::sync::mpsc::UnboundedReceiver<signaling_proto::SignalPayload>,
    body: tauri::async_runtime::JoinHandle<()>,
) {
    tokio::pin!(body);
    let mut linked = true;
    loop {
        tokio::select! {
            payload = incoming.recv(), if linked => match payload {
                Some(payload) => {
                    if let Err(e) = peer.handle_signal(payload).await {
                        tracing::debug!("LAN signal failed: {e:#}");
                    }
                }
                None => {
                    tracing::info!(session = peer.id, "LAN link closed, the session goes on");
                    linked = false;
                }
            },
            _ = &mut body => break,
        }
    }
    peer.close().await;
}

/// Reports the network path (LAN / direct / TURN relay) of an established session to the
/// UI, and again whenever it changes, until the session ends.
/// Follows a session's network path; when `viewing`, also reports every second the traffic
/// and the CPU/memory this app uses, for the viewer toolbar.
fn watch_path(app: &AppHandle, info: SessionInfo, session: SessionId, viewing: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last = None;
        let mut tick = 0u64;
        let mut traffic: Option<((u64, u64), Instant)> = None;
        let sampler = Arc::new(Mutex::new(None::<stream::usage::UsageSampler>));
        let mut usage: Option<stream::usage::Usage> = None;
        loop {
            if tick.is_multiple_of(3) {
                let path = info.connection_path().await;
                if path.is_some() && path != last {
                    last = path;
                    let service = app.state::<Service>();
                    service.shared.view_event(
                        &app,
                        session,
                        UiEvent::ConnectionPath { session, path },
                    );
                }
            }
            if viewing {
                if tick.is_multiple_of(2) {
                    let sampler = sampler.clone();
                    usage = tauri::async_runtime::spawn_blocking(move || {
                        let mut sampler = sampler.lock().unwrap();
                        sampler
                            .get_or_insert_with(stream::usage::UsageSampler::new)
                            .sample()
                    })
                    .await
                    .ok()
                    .flatten();
                }
                if let Some(now) = info.traffic().await {
                    let at = Instant::now();
                    if let Some(((sent, received), then)) = traffic {
                        let secs = at.duration_since(then).as_secs_f64().max(0.001);
                        let kbps = |bytes: u64| (bytes as f64 * 8.0 / 1000.0 / secs) as u32;
                        app.state::<Service>().shared.view_event(
                            &app,
                            session,
                            UiEvent::ViewStats {
                                session,
                                rx_kbps: kbps(now.1.saturating_sub(received)),
                                tx_kbps: kbps(now.0.saturating_sub(sent)),
                                cpu: usage.map(|u| u.cpu_percent),
                                ram_mb: usage.map(|u| (u.memory_bytes / 1_000_000) as u32),
                            },
                        );
                    }
                    traffic = Some((now, at));
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
            tick += 1;
            let shared = app.state::<crate::service::Service>();
            if !shared.is_session_active(session) {
                break;
            }
        }
    });
}

/// Logs WebRTC connection failures of a session.
fn watch_state(app: &AppHandle, peer: &PeerSession, session: SessionId) {
    let mut state = peer.state();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while state.changed().await.is_ok() {
            let current = *state.borrow_and_update();
            tracing::info!(session, %current, "peer connection state");
            match current {
                ConnectionState::Failed => {
                    log(&app, "error", "connessione con il partner persa");
                    // Do not leave a frozen picture or a stale "shared" banner behind.
                    let service = app.state::<Service>();
                    service.lose_view(session);
                    service.stop_hosting(session);
                    break;
                }
                ConnectionState::Closed => {
                    // The peer link is gone: close the viewer / sharing banner if still open.
                    let service = app.state::<Service>();
                    service.lose_view(session);
                    service.stop_hosting(session);
                    break;
                }
                _ => {}
            }
        }
    });
}

/// Remote-only computer (ADR 0059). On Windows with the service installed, the setting of
/// the computer (the pre-login host, SYSTEM, has the user's copied preference instead).
/// What the preferences show about the virtual display's size.
#[derive(Debug, Clone, serde::Serialize)]
pub struct VirtualSize {
    pub sizes: Vec<(u32, u32)>,
    pub fixed: Option<(u32, u32)>,
}

fn remote_only(store: &Store) -> bool {
    #[cfg(windows)]
    if !crate::logon_host() && agent::windows::is_service_installed(crate::service_name()) {
        return agent::windows::remote_only_owner(crate::service_name()).is_some();
    }
    store.remote_only()
}

/// Host: the channels opened by a partner that is not authenticated yet, which may also
/// never open them; the session is then closed instead of kept waiting.
async fn host_channels(
    channels: UnboundedReceiver<Arc<dyn DataChannel>>,
) -> Option<SessionChannels> {
    tokio::time::timeout(OPEN_TIMEOUT, transport::sort_channels(channels))
        .await
        .ok()
        .flatten()
}

async fn wait_open(channel: &Arc<dyn DataChannel>) -> bool {
    matches!(
        tokio::time::timeout(OPEN_TIMEOUT, diag::wait_open(channel)).await,
        Ok(Ok(()))
    )
}

/// Host side: verify the password, ask the local user, then share the screen.
async fn serve_partner(
    app: &AppHandle,
    shared: &Arc<Shared>,
    session: SessionId,
    from: PeerId,
    info: SessionInfo,
    channels: SessionChannels,
    video: Arc<VideoSender>,
) {
    let SessionChannels {
        control: channel,
        files,
        audio,
        fs,
    } = channels;
    if !wait_open(&channel).await {
        log(
            app,
            "warn",
            format!("{from}: connessione diretta non riuscita"),
        );
        return;
    }
    let Some(transcript) = info.transcript().await else {
        log(
            app,
            "error",
            "impossibile leggere i certificati della connessione",
        );
        return;
    };

    let temporary = shared.password();
    let personal = shared.personal.lock().unwrap().clone();
    // Which password the viewer tries, for counting wrong guesses.
    let personal_attempt = AtomicBool::new(false);
    let personal_started = Mutex::new(None);
    let refuse_early = |personal: bool| {
        personal_attempt.store(personal, Ordering::Relaxed);
        if !personal {
            return shared
                .source_locked_out(from.as_str())
                .then_some(Refusal::TooManyAttempts);
        }
        let started = shared.personal_attempt();
        *personal_started.lock().unwrap() = started;
        started.is_none().then_some(Refusal::TooManyAttempts)
    };
    // Guesses made in parallel all check the same password: one that is right but was
    // replaced meanwhile (after wrong guesses) no longer counts.
    let approve = |unattended: bool, name: Option<String>| {
        let who = peer_label(&from, name.as_deref());
        let (temporary, personal) = (&temporary, &personal);
        let started = *personal_started.lock().unwrap();
        async move {
            if unattended {
                let still_valid = shared.personal.lock().unwrap().as_ref() == personal.as_ref();
                return match started {
                    Some(started) if shared.personal_ok(started) && still_valid => Ok(()),
                    _ => Err(Refusal::TooManyAttempts),
                };
            }
            if shared.password() != *temporary {
                return Err(Refusal::Rejected);
            }
            if ask_user(app, shared, session, &who).await {
                Ok(())
            } else {
                Err(Refusal::Rejected)
            }
        }
    };
    let my_name = shared.display_name.lock().unwrap().clone();
    let secrets = handshake::HostSecrets {
        temporary: &temporary,
        personal: personal.as_deref(),
    };
    // Nobody may keep a half-open session waiting forever (the user's answer included).
    let result = tokio::time::timeout(
        AUTH_TIMEOUT,
        handshake::authenticate_host(
            &channel,
            secrets,
            transcript,
            refuse_early,
            approve,
            my_name.as_deref(),
        ),
    )
    .await
    .unwrap_or(Err(HandshakeError::Timeout));
    let unattended = matches!(result, Ok((Access::Unattended, _)));
    // From here on the partner is shown with its name, if it set one.
    let peer_name = result.as_ref().ok().and_then(|(_, name)| name.clone());
    let who = peer_label(&from, peer_name.as_deref());
    let result = result.map(|(access, _)| access);
    match result {
        Ok(Access::Approved) => {}
        Ok(Access::Unattended) => {
            if !crate::cli::attached() {
                crate::show_main_window(app);
            }
            log(
                app,
                "info",
                format!("{who} connesso con la password personale (accesso non presidiato)"),
            );
        }
        Err(HandshakeError::BadPassword) => {
            // A wrong personal password already counts (from its start).
            if !personal_attempt.load(Ordering::Relaxed) {
                shared.record_failure(app, from.as_str());
            }
            log(app, "warn", format!("{who}: password errata"));
            linger(&channel).await;
            return;
        }
        Err(e) => {
            log(app, "warn", format!("{who}: {e}"));
            linger(&channel).await;
            return;
        }
    }

    let (stop_tx, stop_rx) = mpsc::unbounded_channel();
    if unattended {
        shared.unattended.lock().unwrap().insert(session);
    }
    {
        let mut hosting = shared.hosting.lock().unwrap();
        // One session per partner, as on its side: a partner that connects again (its old
        // window closed, its app restarted) replaces what is left of the previous sessions,
        // which could otherwise keep sharing the screen side by side.
        for (old, host) in hosting.iter().filter(|(_, h)| h.partner == from) {
            tracing::info!(
                session,
                old,
                "{from} connected again, ending its previous session"
            );
            let _ = host.commands.send(HostCommand::Stop);
        }
        hosting.insert(
            session,
            HostCtl {
                commands: stop_tx,
                partner: from.clone(),
            },
        );
    }
    watch_path(app, info.clone(), session, false);
    // Before Windows login the host is SYSTEM: its files are the whole computer's, so the
    // partner gets neither the file manager nor clipboard files there.
    let allowed = shared.store.host_permissions();
    let logon = crate::logon_host();
    // The partner's file manager (ADR 0053): what it copies is written to the activity list.
    let file_manager = tokio::spawn({
        let (app, who) = (app.clone(), who.clone());
        async move {
            let Ok(channel) = fs.await else { return };
            if logon {
                stream::fs::refuse(
                    channel,
                    "trasferimento file non disponibile prima dell'accesso a Windows",
                )
                .await;
            } else if !allowed.files {
                stream::fs::refuse(
                    channel,
                    "trasferimento file non consentito su questo computer",
                )
                .await;
            } else {
                stream::fs::serve(channel, |message| {
                    log(&app, "info", format!("{who} {message}"))
                })
                .await;
            }
        }
    });
    emit(
        app,
        UiEvent::HostingStarted {
            session,
            peer: who.clone(),
        },
    );
    let hosting_since = Instant::now();
    let config = StreamConfig {
        source: Source::Screen { display_id: None },
        // Windows: use the SYSTEM agent (if running) so UAC/lock screen work. The host before
        // login is SYSTEM itself and captures directly.
        agent_product: (!crate::logon_host()).then(|| crate::agent_product().to_owned()),
        // Computers used only remotely: the viewer may set the screen to its window size.
        resize_display: remote_only(&shared.store),
        virtual_size: shared
            .store
            .virtual_size()
            .filter(|s| stream::virtual_sizes().contains(s)),
        allow_clipboard: allowed.clipboard && !logon,
        ..StreamConfig::default()
    };
    let mut chat = ChatLimiter::default();
    session::serve_host(
        channel,
        files,
        audio,
        video,
        config,
        stop_rx,
        |event| match event {
            HostEvent::Started { width, height } => log(
                app,
                "info",
                format!("schermo condiviso con {who} ({width}x{height})"),
            ),
            HostEvent::Failed(e) => log(app, "error", capture_error_message(&e)),
            HostEvent::ControlUnavailable(e) => log(
                app,
                "warn",
                format!("{who} può vedere ma non controllare: {e}"),
            ),
            HostEvent::ControlActive => log(
                app,
                "info",
                format!("{who} sta controllando mouse e tastiera"),
            ),
            HostEvent::ControlFailing(e) => log(
                app,
                "warn",
                format!("il controllo remoto da {who} non funziona: {e}"),
            ),
            HostEvent::Chat(text) => {
                let Some(text) = chat.accept(text) else {
                    return;
                };
                shared.host_chat_line(session, false, &text);
                // A small window on top, top right: seen even over full-screen apps,
                // without taking the keyboard away from what the user is doing.
                crate::open_chat_popup(app, session, &who);
                emit(
                    app,
                    UiEvent::HostChat {
                        session,
                        peer: who.clone(),
                        text,
                    },
                );
            }
            // Logged to file by the stream crate; too frequent for the activity list.
            HostEvent::Quality { .. } => {}
            HostEvent::Transfer(p) => emit(app, transfer_event(session, p)),
            HostEvent::InputBlocked(blocked) => {
                let message = if blocked {
                    format!("{who} ha bloccato mouse e tastiera di questo computer (Esc tre volte per riprenderli)")
                } else {
                    format!("mouse e tastiera di nuovo attivi ({who})")
                };
                log(app, "info", message);
                emit(app, UiEvent::HostingInputBlocked { session, blocked });
            }
            HostEvent::Clipboard(message) => {
                log(app, "info", format!("appunti con {who}: {message}"))
            }
            HostEvent::Resolution(mode) => {
                let message = match &mode {
                    Some(m) => format!(
                        "{who} ha portato lo schermo a {}×{}{} (torna com'era alla fine della sessione)",
                        m.width / m.scale.max(1),
                        m.height / m.scale.max(1),
                        if m.scale > 1 { " HiDPI" } else { "" }
                    ),
                    None => "risoluzione dello schermo ripristinata".to_owned(),
                };
                log(app, "info", message);
                emit(app, UiEvent::HostingResolution { session, mode });
            }
            HostEvent::Ended(reason) => log(
                app,
                "info",
                format!("condivisione con {who} terminata: {reason}"),
            ),
        },
    )
    .await;
    file_manager.abort();
    shared.hosting.lock().unwrap().remove(&session);
    shared.unattended.lock().unwrap().remove(&session);
    shared.host_chats.lock().unwrap().remove(&session);
    crate::close_chat_popup(app, session);
    emit(
        app,
        UiEvent::HostingEnded {
            session,
            peer: who.clone(),
            duration_secs: hosting_since.elapsed().as_secs(),
        },
    );
    // The popup with the duration lives in the main window, which may be in the tray (the
    // terminal shows the duration itself).
    if !crate::cli::attached() {
        crate::show_main_window(app);
    }
    // A password that served one connection is not reused for the next one.
    shared.rotate_password(app);
    log(
        app,
        "info",
        "connessione terminata: nuova password generata",
    );
}

/// Turns capture errors into something the user can act on.
fn transfer_event(session: SessionId, p: stream::files::TransferProgress) -> UiEvent {
    UiEvent::Transfer {
        session,
        sending: p.sending,
        done: p.done,
        total: p.total,
        bytes_per_sec: p.bytes_per_sec,
        finished: p.finished,
    }
}

/// How a partner is shown: "Name (123 456 789)" if it set a name, else its id.
fn peer_label(id: &PeerId, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("{name} ({id})"),
        None => id.to_string(),
    }
}

fn capture_error_message(error: &str) -> String {
    let lower = error.to_lowercase();
    if lower.contains("permission") || lower.contains("tcc") || lower.contains("permessi") {
        "impossibile catturare lo schermo: concedi a Kronos Remote Support il permesso \
         \"Registrazione schermo\" (Impostazioni di Sistema > Privacy e sicurezza) e riavvia l'app"
            .into()
    } else if lower.contains("not supported") {
        "la condivisione dello schermo non è ancora disponibile su questo sistema".into()
    } else {
        format!("impossibile condividere lo schermo: {error}")
    }
}

/// Keeps a refused session open briefly so the "denied" message reaches the viewer
/// (closing at once could drop it, leaving the viewer waiting).
async fn linger(channel: &Arc<dyn DataChannel>) {
    let _ = tokio::time::timeout(REFUSAL_LINGER, async {
        while channel.poll().await.is_some() {}
    })
    .await;
}

/// Shows the approval popup and waits for the answer (rejects on timeout).
async fn ask_user(app: &AppHandle, shared: &Arc<Shared>, session: SessionId, from: &str) -> bool {
    // Before login nobody can approve: only the personal password gets in.
    if crate::logon_host() {
        log(
            app,
            "info",
            format!(
                "connessione da {from} rifiutata: prima dell'accesso a Windows serve la password personale"
            ),
        );
        return false;
    }
    let (tx, rx) = oneshot::channel();
    shared.approvals.lock().unwrap().insert(session, tx);
    // Answered in the terminal when `kronos-remote` is running (ADR 0078); the window
    // still has the popup if someone opens it.
    if !crate::cli::attached() {
        crate::show_main_window(app);
    }
    emit(
        app,
        UiEvent::ApprovalRequest {
            session,
            peer: from.to_string(),
            timeout_secs: APPROVAL_TIMEOUT.as_secs(),
        },
    );
    let accepted = matches!(
        tokio::time::timeout(APPROVAL_TIMEOUT, rx).await,
        Ok(Ok(true))
    );
    shared.approvals.lock().unwrap().remove(&session);
    emit(app, UiEvent::ApprovalClosed { session });
    if !accepted {
        log(app, "info", format!("connessione da {from} rifiutata"));
    }
    accepted
}

/// Viewer side: authenticate with the partner's password, then receive the screen.
#[allow(clippy::too_many_arguments)]
async fn view_partner(
    app: &AppHandle,
    shared: &Arc<Shared>,
    session: SessionId,
    partner: PeerId,
    info: SessionInfo,
    channels: SessionChannels,
    tracks: UnboundedReceiver<Arc<dyn TrackRemote>>,
    credential: &Credential,
) {
    let SessionChannels {
        control: channel,
        files,
        audio,
        fs,
    } = channels;
    let (cancel_tx, cancel_rx) = oneshot::channel::<String>();
    shared.connecting.lock().unwrap().insert(session, cancel_tx);
    let my_name = shared.display_name.lock().unwrap().clone();
    let timeout = if credential.personal {
        PERSONAL_AUTH_TIMEOUT
    } else {
        AUTH_TIMEOUT
    };
    let setup = async {
        if !wait_open(&channel).await {
            return Err("impossibile stabilire la connessione con il partner".to_owned());
        }
        let transcript = info
            .transcript()
            .await
            .ok_or("impossibile leggere i certificati della connessione")?;
        let waiting = if credential.personal {
            "verifica della password personale..."
        } else {
            "verifica password, in attesa di conferma dal partner..."
        };
        log(app, "info", waiting);
        match tokio::time::timeout(
            timeout,
            handshake::authenticate_viewer(
                &channel,
                &credential.secret,
                credential.personal,
                transcript,
                my_name.as_deref(),
            ),
        )
        .await
        {
            Ok(Ok(name)) => Ok(name),
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err("nessuna risposta dal partner".to_owned()),
        }
    };
    let outcome = tokio::select! {
        result = setup => result,
        reason = cancel_rx => Err(reason.unwrap_or_else(|_| "connessione interrotta".into())),
    };
    shared.connecting.lock().unwrap().remove(&session);
    let peer_name = match outcome {
        Ok(name) => name,
        Err(message) => {
            log(app, "error", message);
            return;
        }
    };

    let (commands_tx, commands) = mpsc::unbounded_channel();
    {
        let mut viewers = shared.viewers.lock().unwrap();
        // Connecting to a device already on screen brings its window forward (lib.rs); two
        // connections racing past that check still end up with one session: the newer one.
        for viewer in viewers.values().filter(|v| v.partner == partner) {
            let _ = viewer.commands.send(ViewerCommand::Stop);
        }
        viewers.insert(
            session,
            ViewerCtl {
                commands: commands_tx,
                partner: partner.clone(),
                frames: None,
                in_flight: 0,
                resyncing: false,
                backlog: Vec::new(),
                fs: None,
            },
        );
    }
    // The file manager is ready once the host's app answers on its channel (ADR 0053).
    let file_manager = tokio::spawn({
        let shared = shared.clone();
        async move {
            if let Ok(channel) = fs.await
                && let Some(viewer) = shared.viewers.lock().unwrap().get_mut(&session)
            {
                viewer.fs = Some(Arc::new(stream::fs::FsClient::new(channel)));
            }
        }
    });
    let viewing_since = Instant::now();
    // Back in: no more attempts.
    shared
        .reconnect
        .lock()
        .unwrap()
        .take_if(|r| r.target == partner);
    let opened = UiEvent::ViewOpened {
        session,
        peer: partner.to_string(),
        peer_name,
    };
    // The main window stops its "connecting" spinner; the viewer window gets it on attach.
    emit(app, opened.clone());
    shared.view_event(app, session, opened);
    // Each remote screen gets its own window; the main one (ID, password, approvals)
    // stays usable, e.g. while others connect to this computer.
    crate::open_view_window(app, session, &partner.to_string());
    watch_path(app, info.clone(), session, true);

    let mut last_rtt_emit: Option<Instant> = None;
    let mut ended = String::from("sessione terminata");
    let mut partner_updating = false;
    // Connect again afterwards: asked by the host, or the connection broke under a session
    // opened with the personal password.
    let mut partner_reconnect = false;
    let mut lost = false;
    let mut chat = ChatLimiter::default();
    session::run_viewer(
        channel,
        files,
        audio,
        tracks,
        commands,
        // On at every connection (the host may refuse it); only what is copied from now on
        // is shared, and the toolbar turns it off.
        true,
        |event| match event {
            ViewerEvent::Started {
                width,
                height,
                hardware,
            } => shared.view_event(
                app,
                session,
                UiEvent::ViewSize {
                    session,
                    width,
                    height,
                    hardware,
                },
            ),
            ViewerEvent::Frame(frame) => shared.send_frame(session, &frame),
            ViewerEvent::Rtt(rtt) => {
                if last_rtt_emit.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
                    last_rtt_emit = Some(Instant::now());
                    shared.view_event(
                        app,
                        session,
                        UiEvent::ViewRtt {
                            session,
                            ms: rtt.as_secs_f64() * 1000.0,
                        },
                    );
                }
            }
            ViewerEvent::Resync => shared.view_event(app, session, UiEvent::ViewResync { session }),
            ViewerEvent::PartnerUsage { cpu, ram_mb } => shared.view_event(
                app,
                session,
                UiEvent::ViewPartnerUsage {
                    session,
                    cpu,
                    ram_mb,
                },
            ),
            ViewerEvent::Quality { kbps, fps, limited } => shared.view_event(
                app,
                session,
                UiEvent::ViewQuality {
                    session,
                    kbps,
                    fps,
                    limited,
                },
            ),
            ViewerEvent::Displays {
                displays,
                current,
                os,
            } => shared.view_event(
                app,
                session,
                UiEvent::ViewDisplays {
                    session,
                    displays,
                    current,
                    os,
                },
            ),
            ViewerEvent::ScreenUnavailable(message) => {
                log(app, "warn", format!("{partner}: {message}"));
                shared.view_event(app, session, UiEvent::ViewNoScreen { session, message });
            }
            ViewerEvent::ControlUnavailable(message) => {
                log(app, "warn", format!("controllo non disponibile: {message}"));
                shared.view_event(
                    app,
                    session,
                    UiEvent::ViewControlUnavailable { session, message },
                );
            }
            ViewerEvent::Clipboard(message) => {
                log(app, "info", format!("appunti con {partner}: {message}"));
                shared.view_event(app, session, UiEvent::ViewNotice { session, message });
            }
            ViewerEvent::Transfer(p) => shared.view_event(app, session, transfer_event(session, p)),
            ViewerEvent::ResolutionAdjustable => {
                shared.view_event(app, session, UiEvent::ViewResolutionAdjustable { session })
            }
            ViewerEvent::DisplayModes {
                modes,
                current,
                user,
            } => shared.view_event(
                app,
                session,
                UiEvent::ViewDisplayModes {
                    session,
                    modes,
                    current,
                    user,
                },
            ),
            ViewerEvent::RestoringResolution => {
                shared.view_event(app, session, UiEvent::ViewRestoringResolution { session })
            }
            ViewerEvent::InputBlocked { blocked, message } => {
                shared.view_event(app, session, UiEvent::ViewInputBlocked { session, blocked });
                if let Some(message) = message {
                    log(app, "info", format!("blocco input del partner: {message}"));
                    shared.view_event(app, session, UiEvent::ViewNotice { session, message });
                }
            }
            ViewerEvent::Cursor(css) => {
                shared.view_event(app, session, UiEvent::ViewCursor { session, css })
            }
            ViewerEvent::SecureAttentionFailed(message) => {
                log(app, "warn", format!("Ctrl+Alt+Canc non inviato: {message}"));
                shared.view_event(app, session, UiEvent::ViewNotice { session, message });
            }
            ViewerEvent::AudioUnavailable(message) => {
                log(app, "warn", format!("audio non disponibile: {message}"));
                shared.view_event(
                    app,
                    session,
                    UiEvent::ViewAudio {
                        session,
                        enabled: false,
                    },
                );
                shared.view_event(app, session, UiEvent::ViewNotice { session, message });
            }
            ViewerEvent::ClipboardEnabled(enabled) => {
                shared.view_event(app, session, UiEvent::ViewClipboard { session, enabled })
            }
            ViewerEvent::Chat(text) => {
                if let Some(text) = chat.accept(text) {
                    shared.view_event(app, session, UiEvent::ViewChat { session, text });
                }
            }
            ViewerEvent::Error(e) => {
                log(
                    app,
                    "error",
                    format!("il partner non può condividere lo schermo: {e}"),
                );
                ended = e;
            }
            ViewerEvent::Ended(reason) => {
                if ended == "sessione terminata" {
                    ended = reason;
                }
            }
            ViewerEvent::PartnerUpdating => partner_updating = true,
            ViewerEvent::PartnerReconnect => partner_reconnect = true,
            ViewerEvent::ConnectionLost => lost = true,
            ViewerEvent::Silent(silent) => {
                shared.view_event(app, session, UiEvent::ViewSilent { session, silent });
            }
        },
    )
    .await;
    // Only with the personal password: a temporary one does not survive the host's restart,
    // and the host before login does not take it.
    let reconnect = (partner_reconnect || lost) && credential.personal;
    if reconnect {
        *shared.reconnect.lock().unwrap() = Some(Reconnect {
            target: partner.clone(),
            credential: credential.clone(),
            until: Instant::now() + RECONNECT_FOR,
        });
        log(app, "info", format!("ricollegamento a {partner}..."));
        reconnect_later(app, shared);
    }

    file_manager.abort();
    shared.viewers.lock().unwrap().remove(&session);
    log(
        app,
        "info",
        format!("sessione con {partner} chiusa: {ended}"),
    );
    emit(
        app,
        UiEvent::ViewClosed {
            session,
            reason: ended,
            updating: partner_updating,
            reconnect,
            duration_secs: viewing_since.elapsed().as_secs(),
        },
    );
    if !reconnect {
        crate::show_main_window(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_device_lists_are_asked_in_turns() {
        let fresh = Some(Duration::from_secs(1));
        let old = Some(Presence::ROUND);
        // 45 devices = 3 groups: 0, 1, 2, then a new round only after ROUND.
        assert_eq!(next_group(3, 0, None, false), Some((0, 1)));
        assert_eq!(next_group(3, 1, fresh, false), Some((1, 2)));
        assert_eq!(next_group(3, 2, fresh, false), Some((2, 0)));
        assert_eq!(next_group(3, 0, fresh, false), None);
        assert_eq!(next_group(3, 0, old, false), Some((0, 1)));
        // Opening the list starts over at once.
        assert_eq!(next_group(3, 2, fresh, true), Some((0, 1)));
        // Up to 20 devices: one group, every ROUND.
        assert_eq!(next_group(1, 0, None, false), Some((0, 0)));
        assert_eq!(next_group(1, 0, fresh, false), None);
        // A list that shrank, or none at all.
        assert_eq!(next_group(2, 5, old, false), Some((0, 1)));
        assert_eq!(next_group(0, 0, None, true), None);
    }
}
