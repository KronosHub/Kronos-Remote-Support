//! What happens on an authenticated session: the host streams its screen and answers
//! control messages; the viewer receives frames, measures latency and asks for keyframes.

use std::sync::Arc;
use std::time::{Duration, Instant};

use protocol::{ControlMsg, InputEvent};
use tokio::sync::mpsc;
use transport::video::{Assembled, SharedPacketStats, VideoFrame, VideoReceiver, VideoSender};
use transport::{DataChannel, DataChannelEvent, TrackRemote};

use crate::rate::{self, RateController};
use crate::sharing::ClipboardShare;
use crate::{StreamChange, StreamConfig, StreamHandle};

const PING_INTERVAL: Duration = Duration::from_secs(1);
const USAGE_INTERVAL: Duration = Duration::from_secs(2);
/// Do not flood the host with keyframe requests while packets keep getting lost.
const MIN_KEYFRAME_REQUEST_GAP: Duration = Duration::from_secs(1);
/// Nothing heard from the partner for this long (it pings every second, the host answers and
/// reports usage every 2 s): the session is over even if no goodbye arrived.
const PEER_TIMEOUT: Duration = Duration::from_secs(20);
/// How often that is checked.
const LIVENESS_CHECK: Duration = Duration::from_secs(1);
/// Viewer: silent host for this long, the window says it is waiting (the session goes on
/// until `PEER_TIMEOUT`).
const PEER_SILENT: Duration = Duration::from_secs(4);
/// How often the host checks where the shared screen sits (see `serve_host`).
const BOUNDS_CHECK: Duration = Duration::from_secs(2);

/// Notes that the partner just spoke (any control message, even one we ignore).
fn heard<T>(at: &mut Instant, value: T) -> T {
    *at = Instant::now();
    value
}
/// Pause between attempts to restart a stream whose capture stopped.
const RESTART_RETRY: Duration = Duration::from_secs(2);
/// Pause between attempts to share a screen while there is none (e.g. no monitor).
const NO_SCREEN_RETRY: Duration = Duration::from_secs(5);

/// The injector for this host session: the local one, or the SYSTEM agent on Windows
/// (so remote control reaches UAC prompts and the lock screen).
enum HostInput {
    Local(input::InputSink),
    /// `bool`: the agent knows Ctrl+Alt+Del (an older one drops the pipe on it).
    #[cfg(windows)]
    Agent(agent::client::AgentInput, bool),
}

impl HostInput {
    /// Starts the agent injector when `agent_product` is set and the agent is running,
    /// otherwise the local one. Blocking (may wait on an OS permission prompt).
    fn start(agent_product: Option<String>) -> anyhow::Result<Self> {
        #[cfg(windows)]
        if let Some(product) = agent_product
            && agent::windows::agent_available(&product)
        {
            let secure_attention = agent::windows::agent_knows_secure_attention(&product);
            return Ok(Self::Agent(
                agent::client::AgentInput::start(move || async move {
                    agent::windows::connect(&product).await
                })?,
                secure_attention,
            ));
        }
        let _ = agent_product;
        Ok(Self::Local(input::InputSink::start()?))
    }

    fn send(&self, event: protocol::InputEvent) {
        match self {
            Self::Local(sink) => sink.send(event),
            #[cfg(windows)]
            Self::Agent(sink, _) => sink.send(event),
        }
    }

    /// Whether Ctrl+Alt+Del can be sent, or why not: only the SYSTEM agent may, and only
    /// one recent enough to know the event.
    fn secure_attention(&self) -> Result<(), String> {
        match self {
            #[cfg(windows)]
            Self::Agent(_, true) => Ok(()),
            #[cfg(windows)]
            Self::Agent(_, false) => Err(
                "il servizio di Kronos sul computer controllato è di una versione precedente: \
                 aprire Kronos su quel computer e confermare l'aggiornamento del servizio \
                 (Preferenze, pulsante Aggiorna)"
                    .to_string(),
            ),
            Self::Local(_) if cfg!(windows) => Err(
                "Ctrl+Alt+Canc richiede il servizio di Kronos sul computer controllato: \
                 attiva \"Controllo finestre di amministratore (UAC)\" o l'accesso non \
                 presidiato nelle sue Preferenze"
                    .to_string(),
            ),
            Self::Local(_) => Err("Ctrl+Alt+Canc esiste solo su Windows".to_string()),
        }
    }

    fn set_area(&self, area: input::Area) {
        match self {
            Self::Local(sink) => sink.set_area(area),
            #[cfg(windows)]
            Self::Agent(sink, _) => sink.set_area(area),
        }
    }

    /// Health of remote control for the user. The agent reports no per-event failures, so
    /// only its applied count is known.
    fn health(&self) -> input::InputHealth {
        match self {
            Self::Local(sink) => sink.health(),
            #[cfg(windows)]
            Self::Agent(sink, _) => input::InputHealth {
                applied: sink.sent(),
                failed: 0,
                last_error: None,
            },
        }
    }
}

async fn send(channel: &Arc<dyn DataChannel>, msg: &ControlMsg) {
    // Never waits for long: a stuck connection (e.g. after this computer slept) must not
    // freeze the session loop, whose liveness check then ends the session.
    if tokio::time::timeout(SEND_TIMEOUT, channel.send_text(&msg.to_json()))
        .await
        .is_err()
    {
        tracing::warn!("control message not sent within {SEND_TIMEOUT:?}");
    }
}

/// Longest wait for a control message to be queued.
const SEND_TIMEOUT: Duration = Duration::from_secs(3);

/// Tells the other side the session ends and waits (at most `BYE_FLUSH`) until the
/// message has left: the connection is closed right after, which would otherwise drop it.
async fn send_bye(channel: &Arc<dyn DataChannel>, reason: &str) {
    send_goodbye(channel, reason, false, false).await;
}

async fn send_goodbye(
    channel: &Arc<dyn DataChannel>,
    reason: &str,
    updating: bool,
    reconnect: bool,
) {
    send(
        channel,
        &ControlMsg::Bye {
            reason: reason.to_owned(),
            updating,
            reconnect,
        },
    )
    .await;
    let _ = tokio::time::timeout(BYE_FLUSH, async {
        while channel.outstanding_bytes().await.unwrap_or(0) > 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
}

/// After a resolution change, wait this long before capturing the screen at its new size.
const RESIZE_SETTLE: Duration = Duration::from_millis(800);

/// Longest wait for a `Bye` to leave before the connection closes.
const BYE_FLUSH: Duration = Duration::from_secs(1);

/// Next control message; `None` once the channel is closed.
async fn recv(channel: &Arc<dyn DataChannel>) -> Option<ControlMsg> {
    loop {
        match channel.poll().await? {
            DataChannelEvent::OnMessage(msg) => {
                if let Some(msg) = ControlMsg::from_json(&msg.data) {
                    return Some(msg);
                }
            }
            DataChannelEvent::OnClose => return None,
            _ => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    Started {
        width: u32,
        height: u32,
    },
    Failed(String),
    /// Screen sharing works but remote control could not be enabled.
    ControlUnavailable(String),
    /// Remote control works: the first viewer input was applied.
    ControlActive,
    /// Viewer input is being received but replaying it fails.
    ControlFailing(String),
    /// A chat message from the viewer.
    Chat(String),
    /// Clipboard sharing news for the user (files received, sent, refused).
    Clipboard(String),
    /// Adaptive quality changed the stream's bitrate.
    Quality {
        kbps: u32,
        fps: u32,
        limited: bool,
    },
    /// The viewer blocked (or unblocked) this computer's own mouse and keyboard.
    InputBlocked(bool),
    /// A clipboard file transfer moved on.
    Transfer(crate::files::TransferProgress),
    /// The viewer set the shared screen to this mode (`None`: back to the user's own).
    Resolution(Option<protocol::ScreenMode>),
    Ended(String),
}

pub enum HostCommand {
    Stop,
    /// The viewer left (reported by the server): end without blaming the host's user.
    PartnerLeft,
    /// A chat message typed on the host, to show on the viewer.
    Chat(String),
    /// Stop the clipboard file transfer under way.
    CancelTransfer,
    /// This app is about to quit to install an update: tell the viewer, then end.
    Updating,
    /// End, telling the viewer why (shown in its summary); with `reconnect` the viewer
    /// connects again by itself.
    End {
        reason: String,
        reconnect: bool,
    },
    /// The person at this computer wants its own resolution back now.
    RestoreResolution,
    /// The size of the virtual display was changed in the preferences (`None`: it follows
    /// the viewer's window): applied now, not from the next session (ADR 0079).
    VirtualSize(Option<(u32, u32)>),
}

/// Host: streams until the viewer leaves, the channel closes or `Stop` arrives.
pub async fn serve_host(
    channel: Arc<dyn DataChannel>,
    files: tokio::sync::oneshot::Receiver<Arc<dyn DataChannel>>,
    audio: tokio::sync::oneshot::Receiver<Arc<dyn DataChannel>>,
    video: Arc<VideoSender>,
    mut config: StreamConfig,
    mut commands: mpsc::UnboundedReceiver<HostCommand>,
    mut on_event: impl FnMut(HostEvent),
) {
    let allow_control = config.allow_control;
    // No display sleep or screen lock while someone is controlling this machine; a monitor
    // already asleep is woken up, so the login or lock screen is on it (ADR 0055).
    let awake = crate::awake::KeepAwake::new();
    awake.user_active();
    // A Mac without a monitor gets a virtual one for the session (ADR 0048).
    let mut screen_keeper: Option<VirtualScreen> = None;
    ensure_screen(&config, &mut screen_keeper).await;
    // `None` while there is no screen to share: the session stays open (chat, files) and
    // the capture is tried again every few seconds.
    let mut handle = match crate::start(config.clone(), video.clone()).await {
        Ok(handle) => Some(handle),
        Err(e) => {
            let message = screen_unavailable_message(&e);
            tracing::warn!("screen not shared yet: {e:#}");
            send(
                &channel,
                &ControlMsg::ScreenUnavailable {
                    message: message.clone(),
                },
            )
            .await;
            on_event(HostEvent::Failed(message));
            None
        }
    };
    // The most this picture is worth: more for large screens (`rate::max_bitrate_for`).
    let pixels = |h: &StreamHandle| u64::from(h.width) * u64::from(h.height);
    let mut rate = RateController::new(rate::max_bitrate_for(
        handle.as_ref().map_or(rate::FULL_HD_PIXELS, pixels),
        config.bitrate_bps,
    ));
    if let Some(handle) = &handle {
        send(&channel, &stream_started(handle)).await;
        on_event(HostEvent::Started {
            width: handle.width,
            height: handle.height,
        });
    }
    // The viewer may set this screen to its window size (computers used remotely, ADR 0061).
    let mut display_resize = crate::resize::DisplayResize::default();
    if config.resize_display
        && capture::resolution::SUPPORTED
        && !fixed_size(&config, &screen_keeper)
    {
        send(&channel, &ControlMsg::ResolutionAdjustable).await;
    }

    // Starting the injector may block on an OS permission prompt: keep it off the runtime.
    let agent_product = config.agent_product.clone();
    let input = if allow_control {
        match tokio::task::spawn_blocking(move || HostInput::start(agent_product)).await {
            Ok(Ok(sink)) => Some(sink),
            Ok(Err(e)) => {
                let message = format!("{e:#}");
                send(
                    &channel,
                    &ControlMsg::InputUnavailable {
                        message: message.clone(),
                    },
                )
                .await;
                on_event(HostEvent::ControlUnavailable(message));
                None
            }
            Err(e) => {
                on_event(HostEvent::ControlUnavailable(e.to_string()));
                None
            }
        }
    } else {
        None
    };
    if let Some(handle) = &handle {
        if let Some(sink) = &input {
            sink.set_area(area(handle.bounds));
        }
        send_displays(&channel, &config, handle.display_id).await;
        let allowed = may_set_resolution(&config, &screen_keeper);
        send_modes(&channel, handle.display_id, allowed, None).await;
    }
    let usage_task = tokio::spawn(report_usage(channel.clone()));
    // The pointer's shape, for the viewer to show the same one (not for the test picture).
    let cursor_stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cursor_task = matches!(config.source, crate::Source::Screen { .. })
        .then(|| tokio::spawn(report_cursor(channel.clone(), cursor_stop.clone())));

    // Report how remote control is going: first success, and failures (once each kind).
    let mut health_check = tokio::time::interval(Duration::from_secs(2));
    let mut reported_active = false;
    let mut reported_error: Option<String> = None;
    // Shared only once the viewer turns it on (`ClipboardMode`).
    let mut clipboard = ClipboardShare::new(files);
    // Ends the session if the viewer goes silent (its app hung or the network died
    // without the connection noticing).
    let mut last_heard = Instant::now();
    let mut liveness = tokio::time::interval(LIVENESS_CHECK);
    // Where the shared screen sits can change while it is captured: unplugging another
    // monitor rearranges the rest, and its position read at the restart may still be the
    // old one. The input area follows it, or clicks land off target.
    let mut bounds_check = tokio::time::interval(BOUNDS_CHECK);
    // This computer's own mouse and keyboard, blocked on the viewer's request; `released`
    // fires when the person here takes them back (Esc ×3).
    let mut local_block: Option<input::block::LocalBlock> = None;
    let (released_tx, mut released) = mpsc::unbounded_channel::<()>();
    // Sound: off until the viewer asks for it.
    let mut sound = crate::sound::HostSound::new(audio);
    // HD on by default; the viewer may limit the stream to 1080p (kept across restarts).
    let mut high_resolution = true;
    // Set while the capture is down and must be started again.
    let mut restart_at = handle
        .is_none()
        .then(|| tokio::time::Instant::now() + NO_SCREEN_RETRY);
    let reason = loop {
        tokio::select! {
            event = clipboard.next() => match event {
                crate::sharing::ClipEvent::Progress(progress) => {
                    on_event(HostEvent::Transfer(progress));
                }
                event => {
                    if let Some(message) = clipboard.handle(event, &channel).await {
                        on_event(HostEvent::Clipboard(message));
                    }
                }
            },
            _ = health_check.tick(), if input.is_some() => {
                let Some(health) = input.as_ref().map(HostInput::health) else { continue };
                if health.applied > 0 && !reported_active {
                    reported_active = true;
                    on_event(HostEvent::ControlActive);
                }
                if let Some(error) = health.last_error
                    && health.failed > 0
                    && reported_error.as_ref() != Some(&error)
                {
                    reported_error = Some(error.clone());
                    send(&channel, &ControlMsg::InputUnavailable { message: error.clone() }).await;
                    on_event(HostEvent::ControlFailing(error));
                }
            }
            Some(()) = released.recv() => {
                local_block = None;
                on_event(HostEvent::InputBlocked(false));
                let message = Some("sbloccati da chi è davanti al computer (Esc ×3)".to_owned());
                send(&channel, &ControlMsg::InputBlocked { blocked: false, message }).await;
            }
            change = async {
                match handle.as_mut() {
                    Some(handle) => handle.changed().await,
                    None => std::future::pending().await,
                }
            }, if restart_at.is_none() => match change {
                StreamChange::Resized { width, height } => {
                    // Resolution lowered or restored for the bandwidth: the viewer restarts
                    // its decoder on the new size, as for another monitor.
                    let hardware = handle.as_ref().map(StreamHandle::hardware);
                    send(&channel, &ControlMsg::StreamStarted { width, height, hardware }).await;
                }
                StreamChange::Ended => {
                    // E.g. leaving the login or lock screen replaced the display or changed its
                    // size: without a restart the viewer would keep a frozen picture.
                    tracing::warn!("screen capture stopped, restarting it");
                    restart_at = Some(tokio::time::Instant::now());
                }
            },
            _ = tokio::time::sleep_until(restart_at.unwrap_or_else(tokio::time::Instant::now)),
                if restart_at.is_some() =>
            {
                let restarted = match handle.as_mut() {
                    Some(current) => restart_stream(&config, &video, current).await,
                    // No screen so far: maybe a monitor was plugged in (or, on a Mac, the
                    // virtual one can be made now).
                    None => {
                        ensure_screen(&config, &mut screen_keeper).await;
                        match crate::start(config.clone(), video.clone()).await {
                            Ok(new) => {
                                rate = RateController::new(rate::max_bitrate_for(
                                    pixels(&new),
                                    config.bitrate_bps,
                                ));
                                handle = Some(new);
                                Ok(())
                            }
                            Err(e) => Err(e),
                        }
                    }
                };
                match restarted {
                    Ok(()) => {
                        let Some(handle) = handle.as_ref() else { continue };
                        restart_at = None;
                        tracing::info!(size = ?(handle.width, handle.height), "screen capture restarted");
                        handle.set_bitrate(rate.bitrate());
                        handle.set_high_resolution(high_resolution);
                        if let Some(sink) = &input {
                            sink.set_area(area(handle.bounds));
                        }
                        send(&channel, &stream_started(handle)).await;
                        send_displays(&channel, &config, handle.display_id).await;
                        let allowed = may_set_resolution(&config, &screen_keeper);
                        send_modes(&channel, handle.display_id, allowed, None).await;
                        on_event(HostEvent::Started { width: handle.width, height: handle.height });
                    }
                    Err(e) => {
                        let retry = if handle.is_some() { RESTART_RETRY } else { NO_SCREEN_RETRY };
                        tracing::debug!("cannot (re)start the screen capture: {e:#}");
                        restart_at = Some(tokio::time::Instant::now() + retry);
                    }
                }
            }
            _ = bounds_check.tick(), if input.is_some() && restart_at.is_none() => {
                let Some(current) = handle.as_mut() else { continue };
                let id = current.display_id;
                let now = tokio::task::spawn_blocking(move || capture::display_bounds(id))
                .await
                .ok()
                .flatten();
                if let Some(bounds) = now
                    && bounds != current.bounds
                {
                    tracing::info!(display = id, old = ?current.bounds, new = ?bounds, "shared screen moved, following it");
                    current.bounds = bounds;
                    if let Some(sink) = &input {
                        sink.set_area(area(bounds));
                    }
                }
            }
            _ = liveness.tick() => {
                if last_heard.elapsed() > PEER_TIMEOUT {
                    tracing::warn!("no message from the viewer for {:?}, ending", last_heard.elapsed());
                    break "il partner non risponde".to_owned();
                }
                if monitor_back(&config, &screen_keeper).await {
                    // Without the virtual screen its capture ends and restarts on the real one.
                    tracing::info!("a monitor is on again: leaving the virtual screen");
                    screen_keeper = None;
                }
            }
            msg = recv(&channel) => match heard(&mut last_heard, msg) {
                Some(ControlMsg::Ping { seq, sent_us }) => {
                    send(&channel, &ControlMsg::Pong { seq, sent_us }).await;
                }
                Some(ControlMsg::RequestKeyframe) => {
                    if let Some(handle) = &handle {
                        handle.request_keyframe();
                    }
                }
                Some(ControlMsg::Chat { text }) => on_event(HostEvent::Chat(text)),
                Some(ControlMsg::ClipboardMode { enabled }) => {
                    // The viewer asks; the host's own setting decides.
                    let refused = enabled && !config.allow_clipboard;
                    clipboard.set_enabled(enabled && !refused, false).await;
                    if refused {
                        send(&channel, &ControlMsg::ClipboardMode { enabled: false }).await;
                    }
                }
                Some(ControlMsg::Clipboard { text }) => clipboard.remote_text(text),
                Some(ControlMsg::TransferCancelled) => {
                    clipboard.cancel_transfer(&channel, false).await;
                    on_event(HostEvent::Clipboard("trasferimento annullato dal partner".into()));
                }
                Some(ControlMsg::BlockInput { enabled }) => {
                    let (blocked, message) = if !enabled {
                        local_block = None;
                        (false, None)
                    } else if local_block.is_some() {
                        (true, None)
                    } else if input.is_none() {
                        (false, Some("controllo remoto non attivo su questo computer".to_owned()))
                    } else {
                        let tx = released_tx.clone();
                        let started = tokio::task::spawn_blocking(move || {
                            input::block::LocalBlock::start(move || {
                                let _ = tx.send(());
                            })
                        })
                        .await;
                        match started {
                            Ok(Ok(block)) => {
                                local_block = Some(block);
                                (true, None)
                            }
                            Ok(Err(e)) => (false, Some(format!("{e:#}"))),
                            Err(e) => (false, Some(e.to_string())),
                        }
                    };
                    tracing::info!(blocked, ?message, "local input block");
                    on_event(HostEvent::InputBlocked(blocked));
                    send(&channel, &ControlMsg::InputBlocked { blocked, message }).await;
                }
                Some(ControlMsg::Audio { enabled }) => {
                    if let Err(message) = sound.set_enabled(enabled).await {
                        send(&channel, &ControlMsg::AudioUnavailable { message }).await;
                    }
                }
                Some(ControlMsg::HighResolution { enabled }) => {
                    tracing::info!(enabled, "viewer set HD");
                    high_resolution = enabled;
                    if let Some(handle) = &handle {
                        handle.set_high_resolution(enabled);
                    }
                }
                Some(ControlMsg::Report { received, lost, rtt_ms }) => {
                    let report = rate::Report {
                        received,
                        lost,
                        rtt: (rtt_ms > 0).then(|| Duration::from_millis(rtt_ms.into())),
                    };
                    tracing::debug!(received, lost, rtt_ms, "viewer report");
                    if let Some(bps) = rate.on_report(report, Instant::now())
                        && let Some(handle) = &handle
                    {
                        handle.set_bitrate(bps);
                        let kbps = bps / 1000;
                        let fps = rate::fps_for(bps, config.fps);
                        let limited = rate.limited();
                        tracing::info!(kbps, fps, received, lost, rtt_ms, "adaptive quality");
                        send(&channel, &ControlMsg::Quality { kbps, fps, limited }).await;
                        on_event(HostEvent::Quality { kbps, fps, limited });
                    }
                }
                Some(ControlMsg::Input { event: InputEvent::SecureAttention }) => {
                    let failure = match &input {
                        Some(sink) => match sink.secure_attention() {
                            Ok(()) => {
                                awake.user_active();
                                sink.send(InputEvent::SecureAttention);
                                None
                            }
                            Err(message) => Some(message),
                        },
                        None => None,
                    };
                    if let Some(message) = failure {
                        tracing::info!("Ctrl+Alt+Del refused: {message}");
                        send(&channel, &ControlMsg::SecureAttentionFailed { message }).await;
                    }
                }
                Some(ControlMsg::Input { event }) => {
                    if let Some(sink) = &input {
                        awake.user_active();
                        sink.send(event);
                    }
                }
                Some(ControlMsg::MatchResolution { width, height, scale })
                    if config.resize_display && !fixed_size(&config, &screen_keeper) =>
                {
                    let Some(display) = handle.as_ref().map(|h| h.display_id) else { continue };
                    let max = if high_resolution { config.max_size } else { (1920, 1080) };
                    let want = capture::resolution::Request { width, height, scale };
                    let had = display_resize.changed().is_some();
                    let changed = display_resize.request(display, want, max).await.is_some()
                        || (had && display_resize.changed().is_none());
                    if changed && restart_at.is_none() {
                        // The capture starts again at the new size (macOS applies the mode
                        // a moment later; Windows' capture would also notice by itself).
                        restart_at = Some(tokio::time::Instant::now() + RESIZE_SETTLE);
                    }
                }
                Some(ControlMsg::SetResolution { width, height, scale }) => {
                    let Some(display) = handle.as_ref().map(|h| h.display_id) else { continue };
                    let allowed = may_set_resolution(&config, &screen_keeper);
                    let mode = capture::resolution::Mode { width, height, scale: scale.max(1), refresh: 0.0 };
                    let restore = width == 0 || height == 0;
                    // The user's own mode, known only while changed: said once restored too.
                    let user = crate::resize::user_mode(display);
                    let mut shown = None;
                    if allowed {
                        let changed = if restore {
                            display_resize.release().await
                        } else {
                            display_resize.set_mode(display, mode).await.is_some()
                        };
                        tracing::info!(width, height, scale, changed, "viewer set the resolution");
                        if changed {
                            // macOS applies the mode a moment later: say the chosen one.
                            shown = if restore { user } else { Some(mode) };
                            let now = (!restore).then(|| screen_mode(&mode));
                            on_event(HostEvent::Resolution(now));
                            if restart_at.is_none() {
                                restart_at = Some(tokio::time::Instant::now() + RESIZE_SETTLE);
                            }
                        }
                    }
                    // The answer the viewer waits for (also when nothing changed).
                    send_modes(&channel, display, allowed, shown).await;
                }
                Some(ControlMsg::SelectDisplay { id }) if handle.as_ref().is_some_and(|h| h.display_id != id) => {
                    // The screen left keeps its own resolution again.
                    if display_resize.release().await {
                        on_event(HostEvent::Resolution(None));
                    }
                    let Some(handle) = handle.as_mut() else { continue };
                    match switch_display(&config, &video, handle, id).await {
                        Ok(()) => {
                            handle.set_bitrate(rate.bitrate());
                            handle.set_high_resolution(high_resolution);
                            if let Some(sink) = &input {
                                sink.set_area(area(handle.bounds));
                            }
                            send(&channel, &stream_started(handle)).await;
                            send_displays(&channel, &config, handle.display_id).await;
                            let allowed = may_set_resolution(&config, &screen_keeper);
                            send_modes(&channel, handle.display_id, allowed, None).await;
                            on_event(HostEvent::Started { width: handle.width, height: handle.height });
                        }
                        Err(e) => tracing::warn!("cannot switch to display {id}: {e:#}"),
                    }
                }
                Some(ControlMsg::Bye { reason, .. }) => break reason,
                Some(_) => {}
                None => break "connessione chiusa".to_owned(),
            },
            cmd = commands.recv() => match cmd {
                Some(HostCommand::Updating) => {
                    send_goodbye(&channel, "il computer remoto si sta aggiornando", true, false)
                        .await;
                    break "chiusa per aggiornare l'app".to_owned();
                }
                Some(HostCommand::CancelTransfer) => {
                    clipboard.cancel_transfer(&channel, true).await;
                    on_event(HostEvent::Clipboard("trasferimento annullato".into()));
                }
                Some(HostCommand::Chat(text)) => {
                    send(&channel, &ControlMsg::Chat { text }).await;
                }
                Some(HostCommand::PartnerLeft) => break "il partner si è disconnesso".to_owned(),
                Some(HostCommand::RestoreResolution) => {
                    let user = display_resize.changed().and_then(crate::resize::user_mode);
                    let restored = display_resize.release().await;
                    if restored {
                        tracing::info!("resolution restored from this computer");
                        on_event(HostEvent::Resolution(None));
                        if restart_at.is_none() {
                            restart_at = Some(tokio::time::Instant::now() + RESIZE_SETTLE);
                        }
                    }
                    if let Some(display) = handle.as_ref().map(|h| h.display_id) {
                        let allowed = may_set_resolution(&config, &screen_keeper);
                        send_modes(&channel, display, allowed, user.filter(|_| restored)).await;
                    }
                }
                Some(HostCommand::VirtualSize(size)) => {
                    config.virtual_size = size;
                    let Some(display) = handle.as_ref().map(|h| h.display_id) else { continue };
                    if !virtual_screen_shared(&screen_keeper, display) {
                        continue;
                    }
                    if let Some(size) = size {
                        // A size a viewer chose gives way to the one of the preferences.
                        if display_resize.release().await {
                            on_event(HostEvent::Resolution(None));
                        }
                        if fit_virtual_size(&screen_keeper, size).await {
                            restart_at = Some(tokio::time::Instant::now() + RESIZE_SETTLE);
                        }
                    } else if config.resize_display && capture::resolution::SUPPORTED {
                        // The viewer may fit it to its window again.
                        send(&channel, &ControlMsg::ResolutionAdjustable).await;
                    }
                    let allowed = may_set_resolution(&config, &screen_keeper);
                    send_modes(&channel, display, allowed, None).await;
                }
                Some(HostCommand::End { reason, reconnect }) => {
                    send_goodbye(&channel, &reason, false, reconnect).await;
                    break reason;
                }
                Some(HostCommand::Stop) | None => {
                    send_bye(&channel, "terminata dall'host").await;
                    break "terminata da te".to_owned();
                }
            },
        }
    };
    usage_task.abort();
    cursor_stop.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Some(task) = cursor_task {
        task.abort();
    }
    // Dropping the sink releases any key or button still held by the viewer.
    stop_in_background(handle, input);
    display_resize.release().await;
    on_event(HostEvent::Ended(reason));
}

/// Tells the viewer, every 2 s, how much CPU and memory sharing costs on this machine.
async fn report_usage(channel: Arc<dyn DataChannel>) {
    let sampler = Arc::new(std::sync::Mutex::new(None::<crate::usage::UsageSampler>));
    let mut tick = tokio::time::interval(USAGE_INTERVAL);
    loop {
        tick.tick().await;
        let sampler = sampler.clone();
        let usage = tokio::task::spawn_blocking(move || {
            let mut sampler = sampler.lock().unwrap();
            sampler
                .get_or_insert_with(crate::usage::UsageSampler::new)
                .sample()
        })
        .await;
        if let Ok(Some(usage)) = usage {
            let msg = ControlMsg::Usage {
                cpu: usage.cpu_percent,
                ram_mb: (usage.memory_bytes / 1_000_000) as u32,
            };
            send(&channel, &msg).await;
        }
    }
}

/// Tells the viewer every change of the pointer's shape (ADR 0077); only the latest one is
/// sent when changes come faster than the channel takes them.
async fn report_cursor(channel: Arc<dyn DataChannel>, stop: Arc<std::sync::atomic::AtomicBool>) {
    let (tx, mut rx) = tokio::sync::watch::channel(None::<crate::cursor::Shape>);
    crate::cursor::watch(stop, move |shape| {
        let _ = tx.send(Some(shape));
    });
    while rx.changed().await.is_ok() {
        let Some(shape) = rx.borrow_and_update().clone() else {
            continue;
        };
        send(&channel, &cursor_message(shape)).await;
    }
}

fn cursor_message(shape: crate::cursor::Shape) -> ControlMsg {
    use base64::Engine;
    match shape {
        crate::cursor::Shape::Named(name) => ControlMsg::Cursor {
            name: Some(name.to_owned()),
            png: None,
            hot_x: 0,
            hot_y: 0,
            scale: 1.0,
        },
        crate::cursor::Shape::Image {
            png,
            hot_x,
            hot_y,
            scale,
        } => ControlMsg::Cursor {
            name: None,
            png: Some(base64::engine::general_purpose::STANDARD.encode(png)),
            hot_x,
            hot_y,
            scale,
        },
    }
}

/// The CSS `cursor` value for a `ControlMsg::Cursor`: the keyword, or the picture at its
/// size in points with the hot spot (in points too), falling back to the arrow.
pub fn cursor_css(
    name: Option<&str>,
    png: Option<&str>,
    hot_x: u32,
    hot_y: u32,
    scale: f32,
) -> String {
    if let Some(name) = name {
        // A hidden pointer stays an arrow: on a Windows partner it is not in the picture, and
        // 2.3.8 hosts sent "none" whenever no mouse was plugged in there.
        if name == "none" {
            return "default".into();
        }
        // Only plain keywords reach the page's style.
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
            return name.to_owned();
        }
        return "default".into();
    }
    let Some(png) = png.filter(|p| {
        p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    }) else {
        return "default".into();
    };
    let scale = if scale.is_finite() {
        scale.clamp(1.0, 4.0)
    } else {
        1.0
    };
    let x = (hot_x as f32 / scale).round() as u32;
    let y = (hot_y as f32 / scale).round() as u32;
    format!("-webkit-image-set(url(\"data:image/png;base64,{png}\") {scale}x) {x} {y}, default")
}

fn area(r: capture::Rect) -> input::Area {
    input::Area {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    }
}

/// Tells the viewer which monitors exist and which one it is seeing.
fn stream_started(handle: &StreamHandle) -> ControlMsg {
    ControlMsg::StreamStarted {
        width: handle.width,
        height: handle.height,
        hardware: Some(handle.hardware()),
    }
}

async fn send_displays(channel: &Arc<dyn DataChannel>, config: &StreamConfig, current: u32) {
    let displays = match config.source {
        crate::Source::Screen { .. } => tokio::task::spawn_blocking(capture::displays)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default(),
        crate::Source::TestPattern { width, height } => vec![capture::Display {
            id: 0,
            name: "Immagine di prova".into(),
            width,
            height,
            scale: 1.0,
            primary: true,
            bounds: capture::Rect::default(),
        }],
    };
    tracing::info!(
        displays = ?displays.iter().map(|d| (d.id, d.width, d.height, d.primary)).collect::<Vec<_>>(),
        "displays offered"
    );
    // More than one monitor: also offer all of them at once.
    let all = (displays.len() > 1).then(|| {
        let (_, (width, height), _) = capture::composite::layout(&displays, None);
        protocol::DisplayInfo {
            id: capture::ALL_DISPLAYS,
            name: "Tutti gli schermi".into(),
            width,
            height,
            primary: false,
            x: 0,
            y: 0,
            area_width: 0,
            area_height: 0,
        }
    });
    let displays = displays
        .into_iter()
        .map(|d| protocol::DisplayInfo {
            id: d.id,
            name: d.name,
            width: d.width,
            height: d.height,
            primary: d.primary,
            x: d.bounds.x.round() as i32,
            y: d.bounds.y.round() as i32,
            area_width: d.bounds.width.round() as u32,
            area_height: d.bounds.height.round() as u32,
        })
        .chain(all)
        .collect();
    let os = Some(std::env::consts::OS.to_owned());
    send(
        channel,
        &ControlMsg::Displays {
            displays,
            current,
            os,
        },
    )
    .await;
}

/// Whether the viewer may pick the shared screen's resolution (ADR 0069): with remote control
/// allowed, on a system that can change it, unless the preferences fix the size of the
/// virtual screen shared.
fn may_set_resolution(config: &StreamConfig, keeper: &Option<VirtualScreen>) -> bool {
    config.allow_control
        && capture::resolution::SUPPORTED
        && matches!(config.source, crate::Source::Screen { .. })
        && !fixed_size(config, keeper)
}

fn screen_mode(m: &capture::resolution::Mode) -> protocol::ScreenMode {
    protocol::ScreenMode {
        width: m.width,
        height: m.height,
        scale: m.scale.max(1),
    }
}

/// Tells the viewer which resolutions it may pick for `display` (none when not `allowed`, or
/// for all the monitors at once), with `current` as the mode it has unless given.
async fn send_modes(
    channel: &Arc<dyn DataChannel>,
    display: u32,
    allowed: bool,
    current: Option<capture::resolution::Mode>,
) {
    let read = if allowed && display != capture::ALL_DISPLAYS {
        tokio::task::spawn_blocking(move || capture::resolution::modes(display))
            .await
            .ok()
            .and_then(|r| r.map_err(|e| tracing::debug!("display modes: {e}")).ok())
    } else {
        None
    };
    let zero = protocol::ScreenMode {
        width: 0,
        height: 0,
        scale: 1,
    };
    let msg = match read {
        Some((modes, now)) => {
            let now = current.unwrap_or(now);
            let user = crate::resize::user_mode(display).unwrap_or(now);
            ControlMsg::DisplayModes {
                display,
                modes: modes.iter().map(screen_mode).collect(),
                current: screen_mode(&now),
                user: screen_mode(&user),
            }
        }
        None => ControlMsg::DisplayModes {
            display,
            modes: Vec::new(),
            current: zero,
            user: zero,
        },
    };
    send(channel, &msg).await;
}

/// Restarts capture on another monitor. The old stream stops first so the two encoders
/// never interleave frames on the track; on failure the previous monitor is restored.
async fn switch_display(
    config: &StreamConfig,
    video: &Arc<VideoSender>,
    handle: &mut StreamHandle,
    id: u32,
) -> anyhow::Result<()> {
    let crate::Source::Screen { .. } = config.source else {
        anyhow::bail!("not a screen source");
    };
    let previous = handle.display_id;
    let with_display = |display_id| StreamConfig {
        source: crate::Source::Screen {
            display_id: Some(display_id),
        },
        ..config.clone()
    };
    stop_and_wait(handle).await;
    match crate::start(with_display(id), video.clone()).await {
        Ok(new) => {
            *handle = new;
            Ok(())
        }
        Err(e) => {
            *handle = crate::start(with_display(previous), video.clone()).await?;
            Err(e)
        }
    }
}

/// Starts the stream again (sizes and placement read afresh): on the same display, or on
/// the main one if that display is gone (macOS swaps displays when leaving the login window).
async fn restart_stream(
    config: &StreamConfig,
    video: &Arc<VideoSender>,
    handle: &mut StreamHandle,
) -> anyhow::Result<()> {
    let with_display = |display_id| StreamConfig {
        source: crate::Source::Screen { display_id },
        ..config.clone()
    };
    let id = handle.display_id;
    stop_and_wait(handle).await;
    let crate::Source::Screen { .. } = config.source else {
        *handle = crate::start(config.clone(), video.clone()).await?;
        return Ok(());
    };
    *handle = match crate::start(with_display(Some(id)), video.clone()).await {
        Ok(new) => new,
        Err(e) => {
            tracing::info!("display {id} unavailable ({e:#}), using the main one");
            crate::start(with_display(None), video.clone()).await?
        }
    };
    Ok(())
}

async fn stop_and_wait(handle: &mut StreamHandle) {
    let stop = handle.stopper();
    let _ = tokio::task::spawn_blocking(stop).await;
}

/// Joining the encoder thread can take up to one capture timeout; keep it off the runtime.
fn stop_in_background(handle: Option<StreamHandle>, input: Option<HostInput>) {
    tokio::task::spawn_blocking(move || {
        drop(input);
        if let Some(mut handle) = handle {
            handle.stop();
        }
    });
}

/// What the viewer reads while this computer has no screen to share.
fn screen_unavailable_message(e: &anyhow::Error) -> String {
    let no_display = e.chain().any(|cause| {
        matches!(
            cause.downcast_ref::<capture::CaptureError>(),
            Some(capture::CaptureError::NoDisplay)
        )
    });
    #[cfg(windows)]
    if agent::windows::session_disconnected() {
        return "la sessione di Windows del partner è scollegata (Desktop remoto chiuso senza uscire): \
                lo schermo compare quando qualcuno vi si ricollega o entra dal PC; intanto la sessione \
                resta aperta per chat e file"
            .into();
    }
    if no_display {
        "nessuno schermo collegato al computer remoto: la sessione resta aperta per chat e file, \
         lo schermo compare appena ne viene collegato uno"
            .into()
    } else {
        format!(
            "schermo del partner non disponibile ({e:#}): la sessione resta aperta per chat e file"
        )
    }
}

/// The virtual monitor of a Mac without one, kept for the session; none elsewhere.
#[cfg(target_os = "macos")]
type VirtualScreen = Arc<capture::virtual_display::VirtualDisplay>;
#[cfg(not(target_os = "macos"))]
enum VirtualScreen {}

/// How long a sleeping monitor gets to wake up before the session falls back to a
/// virtual one.
#[cfg(target_os = "macos")]
const WAKE_TIMEOUT: Duration = Duration::from_secs(5);

/// macOS: with no monitor at all, makes a virtual one (kept in `keeper`) so there is
/// something to share. A monitor that is only asleep (being woken by `KeepAwake`) is waited
/// for instead: the login or lock screen appears there. A Mac used only remotely without a
/// built-in screen (Mac mini, Studio) always gets one, made the main display with the
/// others mirroring it: a Mac mini without a monitor can keep a stand-in display that
/// captures shrunk and discoloured, with the mouse off target (ADR 0064). Elsewhere,
/// nothing (a missing monitor leaves the session waiting).
#[cfg(target_os = "macos")]
async fn ensure_screen(config: &StreamConfig, keeper: &mut Option<VirtualScreen>) {
    use capture::virtual_display::{self, Monitors, monitors};
    if keeper.is_some() || !matches!(config.source, crate::Source::Screen { .. }) {
        return;
    }
    let remote_only = config.resize_display;
    let size = config.virtual_size;
    let made = tokio::task::spawn_blocking(move || {
        virtual_display::log_displays();
        if remote_only && !virtual_display::has_builtin() {
            let screen = virtual_display::shared()?;
            if let Err(e) = screen.take_over() {
                tracing::warn!("virtual display not made the main one: {e}");
                return Err(e);
            }
            if let Some(size) = size {
                // Also when the display already existed, set to another size by a viewer.
                set_virtual_size(&screen, size);
            }
            return Ok(Some(screen));
        }
        // The always-on display of the background process holds the desktop (ADR 0079).
        if virtual_display::always_on_main().is_some() {
            return virtual_display::shared().map(Some);
        }
        let mut state = monitors();
        if state == Monitors::Asleep {
            tracing::info!("the monitor is asleep: waking it up");
            let deadline = Instant::now() + WAKE_TIMEOUT;
            while state == Monitors::Asleep && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(200));
                state = monitors();
            }
        }
        let none = state != Monitors::On
            || match capture::displays() {
                Ok(displays) => displays.is_empty(),
                Err(e) => matches!(e, capture::CaptureError::NoDisplay),
            };
        if none {
            virtual_display::shared().map(Some)
        } else {
            Ok(None)
        }
    })
    .await;
    match made {
        Ok(Ok(Some(screen))) => {
            tracing::info!(id = screen.id(), remote_only, "sharing a virtual display");
            *keeper = Some(screen);
        }
        Ok(Err(e)) => tracing::warn!("no virtual display: {e}"),
        Ok(Ok(None)) | Err(_) => {}
    }
}

/// macOS: brings the virtual display to `(width, height)` and waits (a few seconds at most)
/// until macOS has applied it, so the capture starts at that size. The always-on display of
/// the background process is resized by that process, which follows the preferences (ADR
/// 0079): here it is only waited for. False when it already had that size (or cannot have
/// it): no need to start the capture again.
#[cfg(target_os = "macos")]
fn set_virtual_size(screen: &VirtualScreen, (width, height): (u32, u32)) -> bool {
    let applied = || {
        capture::displays()
            .is_ok_and(|all| all.iter().any(|d| d.id == screen.id() && d.width == width))
    };
    if applied() {
        return false;
    }
    if !screen.is_always_on() {
        let want = capture::resolution::Request {
            width,
            height,
            scale: 1.0,
        };
        match capture::resolution::set(screen.id(), want) {
            Ok(Some(_)) => {}
            Ok(None) => return false,
            Err(e) => {
                tracing::warn!("virtual display size not set: {e}");
                return false;
            }
        }
    }
    // macOS applies the mode a moment later: capture once it has.
    let deadline = Instant::now() + WAKE_TIMEOUT;
    while !applied() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    let done = applied();
    tracing::info!(width, height, done, "virtual display at the size chosen");
    // Not applied yet: the capture starts again anyway, it notices a later change by itself.
    true
}

/// Whether the screen being shared is the session's virtual display.
#[cfg(target_os = "macos")]
fn virtual_screen_shared(keeper: &Option<VirtualScreen>, display: u32) -> bool {
    keeper.as_ref().is_some_and(|screen| screen.id() == display)
}

#[cfg(not(target_os = "macos"))]
fn virtual_screen_shared(_keeper: &Option<VirtualScreen>, _display: u32) -> bool {
    false
}

/// Sets the shared virtual display to `size` off the runtime; true when the capture should
/// start again.
#[cfg(target_os = "macos")]
async fn fit_virtual_size(keeper: &Option<VirtualScreen>, size: (u32, u32)) -> bool {
    let Some(screen) = keeper.clone() else {
        return false;
    };
    tokio::task::spawn_blocking(move || set_virtual_size(&screen, size))
        .await
        .unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
async fn fit_virtual_size(_keeper: &Option<VirtualScreen>, _size: (u32, u32)) -> bool {
    false
}

/// The shared screen is a virtual display whose size the preferences fix (ADR 0065): the
/// viewer may not change it.
fn fixed_size(config: &StreamConfig, keeper: &Option<VirtualScreen>) -> bool {
    config.virtual_size.is_some() && keeper.is_some()
}

#[cfg(not(target_os = "macos"))]
async fn ensure_screen(_config: &StreamConfig, _keeper: &mut Option<VirtualScreen>) {}

/// macOS: true when the session shares a virtual screen but a real monitor is on again
/// (woken up late, or plugged in): the virtual one should go, so the capture moves there.
/// Not for a Mac used only remotely, whose virtual display stays for the whole session, nor
/// for the always-on display (ADR 0079), there with or without monitors.
#[cfg(target_os = "macos")]
async fn monitor_back(config: &StreamConfig, keeper: &Option<VirtualScreen>) -> bool {
    use capture::virtual_display::{Monitors, monitors};
    keeper.as_ref().is_some_and(|screen| !screen.is_always_on())
        && !config.resize_display
        && tokio::task::spawn_blocking(|| monitors() == Monitors::On)
            .await
            .unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
async fn monitor_back(_config: &StreamConfig, _keeper: &Option<VirtualScreen>) -> bool {
    false
}

#[derive(Debug, Clone)]
pub enum ViewerEvent {
    Started {
        width: u32,
        height: u32,
        /// Encoded by the host's video chip (true) or processor (false); None: older host.
        hardware: Option<bool>,
    },
    Frame(VideoFrame),
    Rtt(Duration),
    /// The host adapted the stream quality to the available bandwidth.
    Quality {
        kbps: u32,
        fps: u32,
        limited: bool,
    },
    /// Clipboard sharing news for the user (files received, sent, refused).
    Clipboard(String),
    /// Clipboard sharing is now on or off (off also when this machine's clipboard is unusable).
    ClipboardEnabled(bool),
    /// A chat message from the host.
    Chat(String),
    /// CPU and memory the partner's app uses.
    PartnerUsage {
        cpu: f32,
        ram_mb: u32,
    },
    /// A keyframe was requested to resync the picture (loss or decoder trouble).
    Resync,
    Error(String),
    /// The partner has no screen to share yet (session stays open; `Started` follows).
    ScreenUnavailable(String),
    /// The host can be watched but not controlled.
    ControlUnavailable(String),
    /// The host's monitors and the one being shown.
    Displays {
        displays: Vec<protocol::DisplayInfo>,
        current: u32,
        /// The host's operating system, when it says (see `ControlMsg::Displays`).
        os: Option<String>,
    },
    /// The host may set its screen to this window's size (`ViewerCommand::MatchResolution`).
    ResolutionAdjustable,
    /// The resolutions the host's shared screen offers (empty: it may not be changed), the
    /// one it has and its user's own (ADR 0069).
    DisplayModes {
        modes: Vec<protocol::ScreenMode>,
        current: protocol::ScreenMode,
        user: protocol::ScreenMode,
    },
    /// Leaving: the host's resolution is being set back before the session ends.
    RestoringResolution,
    /// The host is quitting to install an update (the session ends next).
    PartnerUpdating,
    /// The host asked to be connected to again (its user logged on): see `Bye`.
    PartnerReconnect,
    /// The session ended without anyone ending it: the host stopped answering, or the
    /// connection broke (e.g. its user logged off, the computer restarted).
    ConnectionLost,
    /// The host has been silent for a few seconds (true) or speaks again (false).
    Silent(bool),
    /// The host's pointer changed: the CSS `cursor` value to show over the picture.
    Cursor(String),
    /// The host's sound cannot be played (here or on the host); the button goes off.
    AudioUnavailable(String),
    /// The host could not send Ctrl+Alt+Del; why.
    SecureAttentionFailed(String),
    /// A clipboard file transfer moved on.
    Transfer(crate::files::TransferProgress),
    /// Whether the host's own mouse and keyboard are blocked, and why not if it failed.
    InputBlocked {
        blocked: bool,
        message: Option<String>,
    },
    Ended(String),
}

pub enum ViewerCommand {
    /// The decoder lost sync (e.g. decode error in the UI).
    RequestKeyframe,
    /// The connection failed or closed under us (nobody ended the session).
    Lost,
    /// A chat message typed on the viewer, to show on the host.
    Chat(String),
    /// Share clipboards with the host (on by default).
    Clipboard(bool),
    Input(protocol::InputEvent),
    SelectDisplay(u32),
    /// HD on (up to the host's full size) or off (at most 1080p).
    HighResolution(bool),
    /// Play the host's sound or not (off by default).
    Audio(bool),
    /// Volume of the host's sound here, 0.0–1.0.
    Volume(f32),
    /// Stop the clipboard file transfer under way.
    CancelTransfer,
    /// Block the host's own mouse and keyboard or not.
    BlockInput(bool),
    /// Set the host's screen to this many device pixels (0×0: its own resolution again).
    MatchResolution {
        width: u32,
        height: u32,
        scale: f32,
    },
    /// Set the host's screen to one of the modes it offered (0×0: its user's own again).
    SetResolution {
        width: u32,
        height: u32,
        scale: u32,
    },
    Stop,
}

/// Longest wait, when leaving, for the host to say its resolution is back.
const RESTORE_WAIT: Duration = Duration::from_secs(3);

/// Leaving a session where the host's screen has another resolution than its user's: asks
/// for it back and waits (at most `RESTORE_WAIT`) for the answer, so the change is undone
/// before the goodbye. The host also restores it by itself when the session ends; this way
/// the person there gets it back first, and the viewer sees it happen. False if the host
/// left meanwhile.
async fn restore_before_leaving(
    channel: &Arc<dyn DataChannel>,
    on_event: &mut impl FnMut(ViewerEvent),
) -> bool {
    on_event(ViewerEvent::RestoringResolution);
    send(
        channel,
        &ControlMsg::SetResolution {
            width: 0,
            height: 0,
            scale: 1,
        },
    )
    .await;
    let answer = tokio::time::timeout(RESTORE_WAIT, async {
        loop {
            match recv(channel).await {
                Some(ControlMsg::DisplayModes {
                    modes,
                    current,
                    user,
                    ..
                }) => {
                    on_event(ViewerEvent::DisplayModes {
                        modes,
                        current,
                        user,
                    });
                    return true;
                }
                Some(ControlMsg::Bye { .. }) | None => return false,
                Some(_) => {}
            }
        }
    })
    .await;
    match answer {
        Ok(open) => open,
        Err(_) => {
            tracing::warn!("host did not confirm its resolution within {RESTORE_WAIT:?}");
            true
        }
    }
}

/// Viewer: receives the host's screen until either side ends the session.
pub async fn run_viewer(
    channel: Arc<dyn DataChannel>,
    files: tokio::sync::oneshot::Receiver<Arc<dyn DataChannel>>,
    audio: tokio::sync::oneshot::Receiver<Arc<dyn DataChannel>>,
    mut tracks: mpsc::UnboundedReceiver<Arc<dyn TrackRemote>>,
    mut commands: mpsc::UnboundedReceiver<ViewerCommand>,
    share_clipboard: bool,
    mut on_event: impl FnMut(ViewerEvent),
) {
    let (frames_tx, mut frames) = mpsc::unbounded_channel::<Assembled>();
    let packets = Arc::new(SharedPacketStats::default());
    let video_task = tokio::spawn({
        let packets = packets.clone();
        async move {
            let Some(track) = tracks.recv().await else {
                return;
            };
            let mut receiver = VideoReceiver::with_stats(track, packets);
            while let Some(event) = receiver.next().await {
                if frames_tx.send(event).is_err() {
                    break;
                }
            }
        }
    });

    // Sound: off until the user turns it on.
    let mut sound = crate::sound::ViewerSound::new(audio);
    let start = Instant::now();
    let mut ping = tokio::time::interval(PING_INTERVAL);
    let mut seq = 0u32;
    let mut last_keyframe_request: Option<Instant> = None;
    let mut want_keyframe = false;
    // Packet counters at the previous report, and the latest RTT, for adaptive quality.
    let mut reported = packets.get();
    let mut last_rtt_ms = 0u32;
    // Only what is copied while sharing is on goes to the host: what was copied before
    // (often a password just pasted somewhere) stays here.
    let mut clipboard = ClipboardShare::new(files);
    clipboard.set_enabled(share_clipboard, false).await;
    let enabled = clipboard.enabled();
    send(&channel, &ControlMsg::ClipboardMode { enabled }).await;
    on_event(ViewerEvent::ClipboardEnabled(enabled));

    let mut last_heard = Instant::now();
    let mut liveness = tokio::time::interval(LIVENESS_CHECK);
    let mut silent = false;
    // The host's screen is not at its user's resolution (`DisplayModes`).
    let mut host_changed = false;
    let reason = loop {
        if want_keyframe
            && last_keyframe_request.is_none_or(|t| t.elapsed() >= MIN_KEYFRAME_REQUEST_GAP)
        {
            send(&channel, &ControlMsg::RequestKeyframe).await;
            last_keyframe_request = Some(Instant::now());
            want_keyframe = false;
            on_event(ViewerEvent::Resync);
        }
        tokio::select! {
            _ = liveness.tick() => {
                if last_heard.elapsed() > PEER_TIMEOUT {
                    tracing::warn!("no message from the host for {:?}, ending", last_heard.elapsed());
                    on_event(ViewerEvent::ConnectionLost);
                    break "il partner non risponde".to_owned();
                }
                if !silent && last_heard.elapsed() > PEER_SILENT {
                    silent = true;
                    on_event(ViewerEvent::Silent(true));
                }
            }
            msg = recv(&channel) => {
                if std::mem::take(&mut silent) {
                    on_event(ViewerEvent::Silent(false));
                }
                match heard(&mut last_heard, msg) {
                    Some(ControlMsg::StreamStarted { width, height, hardware }) => {
                        on_event(ViewerEvent::Started { width, height, hardware });
                    }
                    Some(ControlMsg::StreamError { message }) => {
                        on_event(ViewerEvent::Error(message.clone()));
                        send_bye(&channel, "condivisione non disponibile").await;
                        break message;
                    }
                    Some(ControlMsg::Pong { sent_us, .. }) => {
                        let now_us = start.elapsed().as_micros() as u64;
                        let rtt = Duration::from_micros(now_us.saturating_sub(sent_us));
                        last_rtt_ms = (rtt.as_millis() as u32).max(1);
                        on_event(ViewerEvent::Rtt(rtt));
                    }
                    Some(ControlMsg::Clipboard { text }) => clipboard.remote_text(text),
                    Some(ControlMsg::TransferCancelled) => {
                        clipboard.cancel_transfer(&channel, false).await;
                        on_event(ViewerEvent::Clipboard("trasferimento annullato dal partner".into()));
                    }
                    // The host does not allow clipboard sharing.
                    Some(ControlMsg::ClipboardMode { enabled: false }) => {
                        if clipboard.enabled() {
                            on_event(ViewerEvent::Clipboard(
                                "il computer remoto non consente la condivisione degli appunti".into(),
                            ));
                        }
                        clipboard.set_enabled(false, false).await;
                        on_event(ViewerEvent::ClipboardEnabled(false));
                    }
                    Some(ControlMsg::Chat { text }) => on_event(ViewerEvent::Chat(text)),
                    Some(ControlMsg::InputBlocked { blocked, message }) => {
                        on_event(ViewerEvent::InputBlocked { blocked, message });
                    }
                    Some(ControlMsg::SecureAttentionFailed { message }) => {
                        on_event(ViewerEvent::SecureAttentionFailed(message));
                    }
                    Some(ControlMsg::Cursor { name, png, hot_x, hot_y, scale }) => {
                        on_event(ViewerEvent::Cursor(cursor_css(
                            name.as_deref(),
                            png.as_deref(),
                            hot_x,
                            hot_y,
                            scale,
                        )));
                    }
                    Some(ControlMsg::AudioUnavailable { message }) => {
                        let _ = sound.set_enabled(false).await;
                        on_event(ViewerEvent::AudioUnavailable(message));
                    }
                    Some(ControlMsg::Usage { cpu, ram_mb }) => {
                        on_event(ViewerEvent::PartnerUsage { cpu, ram_mb })
                    }
                    Some(ControlMsg::Quality { kbps, fps, limited }) => {
                        on_event(ViewerEvent::Quality { kbps, fps, limited })
                    }
                    Some(ControlMsg::Displays { displays, current, os }) => {
                        on_event(ViewerEvent::Displays { displays, current, os });
                    }
                    Some(ControlMsg::InputUnavailable { message }) => {
                        on_event(ViewerEvent::ControlUnavailable(message));
                    }
                    Some(ControlMsg::ScreenUnavailable { message }) => {
                        on_event(ViewerEvent::ScreenUnavailable(message));
                    }
                    Some(ControlMsg::ResolutionAdjustable) => on_event(ViewerEvent::ResolutionAdjustable),
                    Some(ControlMsg::DisplayModes { modes, current, user, .. }) => {
                        // Changed by us (or another viewer): set back before leaving.
                        host_changed = !modes.is_empty() && current != user;
                        on_event(ViewerEvent::DisplayModes { modes, current, user });
                    }
                    Some(ControlMsg::Bye {
                        reason,
                        updating,
                        reconnect,
                    }) => {
                        if updating {
                            on_event(ViewerEvent::PartnerUpdating);
                        }
                        if reconnect {
                            on_event(ViewerEvent::PartnerReconnect);
                        }
                        break reason;
                    }
                    Some(_) => {}
                    None => {
                        on_event(ViewerEvent::ConnectionLost);
                        break "connessione chiusa".to_owned();
                    }
                }
            }
            Some(event) = frames.recv() => match event {
                Assembled::Frame(frame) => on_event(ViewerEvent::Frame(frame)),
                Assembled::Lost => want_keyframe = true,
            },
            cmd = commands.recv() => match cmd {
                Some(ViewerCommand::RequestKeyframe) => want_keyframe = true,
                Some(ViewerCommand::Chat(text)) => send(&channel, &ControlMsg::Chat { text }).await,
                Some(ViewerCommand::Clipboard(enabled)) => {
                    clipboard.set_enabled(enabled, false).await;
                    let enabled = clipboard.enabled();
                    send(&channel, &ControlMsg::ClipboardMode { enabled }).await;
                    on_event(ViewerEvent::ClipboardEnabled(enabled));
                }
                Some(ViewerCommand::Input(event)) => send(&channel, &ControlMsg::Input { event }).await,
                Some(ViewerCommand::SelectDisplay(id)) => send(&channel, &ControlMsg::SelectDisplay { id }).await,
                Some(ViewerCommand::HighResolution(enabled)) => {
                    send(&channel, &ControlMsg::HighResolution { enabled }).await;
                }
                Some(ViewerCommand::BlockInput(enabled)) => {
                    send(&channel, &ControlMsg::BlockInput { enabled }).await;
                }
                Some(ViewerCommand::MatchResolution { width, height, scale }) => {
                    send(&channel, &ControlMsg::MatchResolution { width, height, scale }).await;
                }
                Some(ViewerCommand::SetResolution { width, height, scale }) => {
                    send(&channel, &ControlMsg::SetResolution { width, height, scale }).await;
                }
                Some(ViewerCommand::Volume(volume)) => sound.set_volume(volume),
                Some(ViewerCommand::CancelTransfer) => {
                    clipboard.cancel_transfer(&channel, true).await;
                    on_event(ViewerEvent::Clipboard("trasferimento annullato".into()));
                }
                Some(ViewerCommand::Audio(enabled)) => {
                    // Speakers first, so the first packets are not lost; host last on stop.
                    match sound.set_enabled(enabled).await {
                        Ok(()) => send(&channel, &ControlMsg::Audio { enabled }).await,
                        Err(message) => on_event(ViewerEvent::AudioUnavailable(message)),
                    }
                }
                Some(ViewerCommand::Lost) => {
                    on_event(ViewerEvent::ConnectionLost);
                    break "connessione con il partner persa".to_owned();
                }
                Some(ViewerCommand::Stop) | None => {
                    if host_changed && !restore_before_leaving(&channel, &mut on_event).await {
                        break "disconnesso".to_owned();
                    }
                    send_bye(&channel, "il partner si è disconnesso").await;
                    break "disconnesso".to_owned();
                }
            },
            event = clipboard.next() => match event {
                crate::sharing::ClipEvent::Progress(progress) => {
                    on_event(ViewerEvent::Transfer(progress));
                }
                event => {
                    if let Some(message) = clipboard.handle(event, &channel).await {
                        on_event(ViewerEvent::Clipboard(message));
                    }
                }
            },
            _ = ping.tick() => {
                let now = packets.get();
                send(&channel, &ControlMsg::Report {
                    received: (now.received - reported.received) as u32,
                    lost: (now.lost - reported.lost) as u32,
                    rtt_ms: last_rtt_ms,
                })
                .await;
                reported = now;
                let sent_us = start.elapsed().as_micros() as u64;
                send(&channel, &ControlMsg::Ping { seq, sent_us }).await;
                seq = seq.wrapping_add(1);
            }
            // Re-check pending keyframe requests that were rate limited.
            _ = tokio::time::sleep(MIN_KEYFRAME_REQUEST_GAP), if want_keyframe => {}
        }
    };
    video_task.abort();
    on_event(ViewerEvent::Ended(reason));
}

#[cfg(test)]
mod tests {
    use super::cursor_css;

    #[test]
    fn cursor_names_pass_and_anything_else_falls_back_to_the_arrow() {
        assert_eq!(cursor_css(Some("text"), None, 0, 0, 1.0), "text");
        assert_eq!(
            cursor_css(Some("nwse-resize"), None, 0, 0, 1.0),
            "nwse-resize"
        );
        assert_eq!(cursor_css(Some("url(x)"), None, 0, 0, 1.0), "default");
        assert_eq!(cursor_css(Some("none"), None, 0, 0, 1.0), "default");
        assert_eq!(cursor_css(None, Some("a\")b"), 0, 0, 1.0), "default");
        assert_eq!(cursor_css(None, None, 0, 0, 1.0), "default");
    }

    #[test]
    fn cursor_pictures_put_the_hot_spot_in_points() {
        assert_eq!(
            cursor_css(None, Some("iVBO+/="), 20, 32, 2.0),
            "-webkit-image-set(url(\"data:image/png;base64,iVBO+/=\") 2x) 10 16, default"
        );
        assert_eq!(
            cursor_css(None, Some("iVBO"), 7, 3, f32::NAN),
            "-webkit-image-set(url(\"data:image/png;base64,iVBO\") 1x) 7 3, default"
        );
    }
}
