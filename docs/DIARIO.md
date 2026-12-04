# Diario sessioni

## 2026-10-07 — Sessione 1: avvio progettazione
- Definiti requisiti: Windows/macOS/Linux, Rust + Tauri, progetto personale/studio, WebRTC con signaling/TURN propri.
- Creati: `CLAUDE.md`, `docs/ARCHITETTURA.md`, `docs/ROADMAP.md`, `docs/STATO.md`, ADR 0001–0003.
- Aperte 6 domande (vedi STATO.md).

## 2026-10-07 — Sessione 2: decisioni + Fase 1
- Confermate proposte: webrtc-rs, decodifica viewer in Rust, Svelte, ID 9 cifre, sviluppo su macOS. Server su VM Oracle Cloud dell'utente. ADR 0004–0009.
- Installato Rust 1.99 (rustup). Inizializzato git e workspace.
- Scritti `capture` (ScreenCaptureKit), `codec` (OpenH264), `capture-poc`.
- Problema risolto: binari crashavano con `Library not loaded: @rpath/libswift_Concurrency.dylib`
  (rpath del crate `screencapturekit` non si propaga). Fix: rpath `/usr/lib/swift` in `.cargo/config.toml`.
- Bloccato su: permesso Registrazione schermo da concedere al terminale.

### Primo test reale Fase 1 (MacBook arm64, display esterno 1920x1080)
- Display trovati: id 3 (1920x1080, scale 1.0), id 1 (3456x2234, scale 2.0). Default ha preso id 3 (primo in lista, non il principale).
- 10 s, schermo quasi statico: 47 frame (4.7 fps, solo frame cambiati), 1 keyframe,
  encode medio 20.05 ms, latenza cattura→bitstream 20.5 ms (max 32.8), 82.7 KiB (67 kbit/s).
- File riprodotto con ffplay: H.264 Constrained Baseline, yuv420p, 1920x1080.
- Rimossi warning OpenH264 (adaptive quantization / background detection non supportati per screen content).
- Valutazione: 1080p@30 regge (20 ms < 33 ms), margine basso. Retina nativo / 60 fps richiederanno VideoToolbox.

### Test sotto carico
| Scenario | Uscita | fps catturati / codificati | encode medio | latenza media (max) | bitrate |
|---|---|---|---|---|---|
| Display esterno, movimento | 1920x1080 | 28.0 / 26.5 | 16.9 ms | 18.0 ms (39.1) | 2236 kbit/s |
| Retina nativo, poco movimento | 3340x2160 | 12.1 / 10.7 | 42.4 ms | 62.6 ms (135.0) | 619 kbit/s |

- Retina a piena risoluzione (3456x2234) falliva: OpenH264 accetta al massimo 3840x2160 (verticale: 2160x3840).
  Fix: `CaptureConfig::max_size` (riquadro larghezza × altezza invece della sola larghezza), costanti
  `codec::MAX_WIDTH`/`MAX_HEIGHT`, errore `CodecError::TooLarge`. PoC: nuovo argomento `--max-height`; 0 = limite encoder.
- Conclusione: OpenH264 regge 1080p@30 (17 ms/frame). Vicino al 4K non arriva a 30 fps (42 ms/frame):
  serve VideoToolbox per risoluzioni alte. Default resta il riquadro 1920x1080.

## 2026-10-07 — Sessione 2 (cont.): Fase 2
- VM Oracle: Linux x86, solo IP. Decisione TLS: Caddy + `<ip>.sslip.io` (ADR 0010).
- webrtc-rs 0.21 ha API nuova (wrapper async su core sans-IO `rtc`): annotato in ADR 0004.
- Scritti: `crates/signaling-proto` (messaggi JSON, `PeerId` 9 cifre), `apps/signaling` (axum, hub con
  sessioni, persistenza ID hashati, rate limit), `crates/transport` (client WS + `PeerSession` con trickle ICE
  e buffer dei candidati arrivati prima della remote description), `tools/peer-poc`, `scripts/e2e-local.sh`.
- Test e2e locale: connessione WebRTC in ~30 ms dopo la creazione sessione, data channel aperto,
  RTT 0.6–1.8 ms. ID host stabile tra riavvii del server.
- Deploy preparato in `deploy/` (Dockerfile, compose, Caddyfile, README). Docker assente sul Mac: build non verificata.
- VM ispezionata (sola lettura): Oracle Linux 9.8 x86_64, ~410 MiB liberi, RustDesk attivo su 21115–21119,
  firewalld con solo ssh + porte RustDesk. Porte 80/443 dall'esterno: timeout (Security List OCI).
- Abbandonato Docker (RAM): deploy nativo con binario musl cross-compilato (cargo-zigbuild, 2.8 MB) +
  systemd + Caddy 2.11.7 (ADR 0011). Installati sul Mac: target musl, zig 0.17, cargo-zigbuild 0.23.4.
- Deploy eseguito con conferma utente: Caddy 2.11.7 (checksum ok), firewalld http/https, servizi `signaling` e
  `caddy` attivi e abilitati. Certificato Let's Encrypt per `<ip-con-trattini>.sslip.io` ottenuto al primo colpo.
  RustDesk non toccato, ancora attivo.
- Test dal Mac via `wss://<ip-con-trattini>.sslip.io/ws`: health ok, host + connect sullo stesso Mac, data channel
  aperto in 1.2 s, RTT 12–50 ms (anomalo rispetto a ~1 ms in locale: da indagare, forse coppia ICE non `host`).
- Memoria VM: signaling ~3 MB, Caddy ~15 MB (cgroup). Visto `dnf` a 520 MB RSS (non nostro; da tenere d'occhio con 1 GB).

## 2026-10-07 — Sessione 2 (cont.): app con GUI, password, conferma
- Richiesta utente: eseguibile con GUI e icona per Mac/Windows/Linux; poi password minuscola + popup di conferma.
- Creata `apps/desktop` (create-tauri-app, Tauri 2.12 + SvelteKit + Svelte 5). Backend: servizio sempre connesso
  al signaling con riconnessione, eventi `service` verso la UI, comandi `get_status/connect_to/new_password/
  respond_approval/set_server`. Logica ping/echo spostata in `transport::diag` (condivisa con `peer-poc`).
- Icona originale (monitor + doppia freccia, gradiente blu→verde acqua) da SVG con `tauri icon`.
- Nuovo crate `auth` (SPAKE2 + HMAC su fingerprint DTLS) e `transport::handshake`. ADR 0012.
  E2E: password errata rifiutata, giusta accettata. Test con l'app: popup mostrato, timeout = rifiuto, "Consenti" = ok.
- Bug trovati in test reale e corretti (ADR 0013):
  1. due istanze con stessa chiave → ID conteso; server ora chiude la connessione sostituita (`replaced`), app a istanza singola;
  2. finestra chiusa = popup invisibile → la X nasconde, tray con Mostra/Esci, richiesta riapre la finestra.
- La VM si è riavviata da sola alle 13:48 UTC (non per nostre azioni); servizi ripartiti automaticamente. Server ridistribuito.
- Windows: utente preferisce CI a cross-compilazione (licenza SDK Microsoft). Linux: CI. Workflow `ci.yml` e `release.yml`. ADR 0014.
- `gh` non autenticato: in attesa di login utente e conferma per creare repo.

## 2026-10-07 — Sessione 2 (cont.): repo GitHub, README, Fase 3
- Repository privato precedente creato (escluso `RUSTDESK/`), README in italiano. CI e release verdi:
  installer v0.1.0 per macOS arm64/x64, Windows (msi, exe), Linux (deb, rpm, AppImage) in release bozza.
- Fase 3 (streaming):
  - nuovi crate `protocol` (messaggi di controllo) e `stream` (pipeline host + logica sessione host/viewer);
  - `transport::video`: `VideoSender` (TrackLocalStaticSample H.264) e `FrameAssembler`/`VideoReceiver` (RTP → access unit, perdite → keyframe);
  - `capture::TestPattern` per test senza schermo; `peer-poc host --source screen|pattern`, `connect --save file.h264`;
  - e2e: 80 frame ricevuti e tutti decodificabili da ffprobe; schermo reale 1080p a 29,5 fps.
- RTT anomalo spiegato: ICE sceglieva a volte l'interfaccia Tailscale (`utun8`). Escluse interfacce tunnel (ADR 0016):
  RTT a regime 0,2 ms.
- App: viewer con canvas + WebCodecs (ADR 0015), toolbar (risoluzione, fps, RTT), schermo intero, Disconnetti;
  banner "schermo condiviso" con Termina lato host. Verificato: app viewer ↔ host CLI (pattern) 1280×720 a 30 fps.
- Richiesta utente: rimossi visualizzazione e cambio server dall'app (ADR 0017).
- App come host: senza permesso Registrazione schermo mostra errore guidato; macOS ha aperto le impostazioni.
  Firma ad-hoc ⇒ permesso da riconcedere a ogni build.

## 2026-10-07 — Sessione 2 (cont.): v0.2.0, Fase 4 e Windows/Linux
- Commit/push Fase 3, tag `v0.2.0` (release in build). Versione app 0.2.0.
- Permesso Registrazione schermo: l'interruttore attivato dall'utente era della build precedente (firma ad-hoc
  cambia a ogni build). Azzerata solo la voce dell'app con `tccutil reset ScreenCapture tech.kronos.desktopremoto`
  e rilanciata la richiesta. Uno screenshot ha catturato per errore un'altra finestra: cancellato subito; ora gli
  screenshot si fanno solo dopo aver verificato che l'app è in primo piano, e solo della zona necessaria.
- Richiesta utente: controllare ed essere controllati da Windows e Linux.
  - crate `input` (enigo + SendInput scancode), tabella tasti fisici per 3 OS, `InputSink` con rilascio tasti;
  - protocollo `Input`/`InputUnavailable`; UI: cattura mouse/rotella/tastiera, interruttore Controllo, "Solo visione";
  - cattura Windows (DXGI duplication) e Linux X11 (GetImage), scaler bilineare; macOS cattura il display principale;
  - verifica cross-target (`cargo clippy --target` Windows/Linux) e workflow `platform-smoke` (Xvfb/xdotool, Windows).
- Non provata l'iniezione sul Mac dello sviluppatore (avrebbe mosso il suo mouse e chiesto permessi al Terminale).
- `platform-smoke` su GitHub, problemi trovati e risolti:
  1. workflow: `cargo build -p capture-poc -p input --example smoke` compilava solo l'esempio;
  2. Linux: puntatore fermo al centro. Prima ipotesi sbagliata (scala RandR di enigo: corretta comunque, ora si usa la
     radice X11 e `XWarpPointer`); causa vera: Xvfb si resetta quando l'ultimo client si disconnette → `-noreset`;
  3. GitHub ha dato errori 500 sul push per qualche minuto (ritentato in automatico).
- Esito finale: Windows (DXGI + SendInput) e Linux X11 (GetImage + WarpPointer/XTest) verdi. Versione 0.3.0.

## 2026-10-07/08 — Sessione 2 (cont.): test reale utente, multi-monitor, v0.4.0
- Test utente (Mac + Windows in Parallels): niente controllo in nessuna direzione; da Windows un solo monitor del Mac.
- Causa del controllo mancante: sul Mac in `/Applications` c'era ancora una mia build locale **0.1.0** (pre-Fase 4),
  non la v0.3.0. Nessun bug trovato nel percorso input (smoke CI verdi).
- Implementata scelta del monitor (ADR 0020). Verificato sui due monitor del Mac via `peer-poc --switch-to`.
- v0.4.0: CI + platform-smoke verdi, release costruita (bozza). Sul Mac installata la build 0.4.0 locale e azzerate
  le voci TCC (Registrazione schermo, Accessibilità) della vecchia build con `tccutil reset ... tech.kronos.desktopremoto`.
- Connessione persa durante il lavoro; ripreso il 2026-10-08.

## 2026-10-08 — Sessione 2 (cont.): accesso non presidiato
- Richiesta utente: controllare i propri dispositivi senza conferma. Implementato con password personale (ADR 0021):
  `auth::derive_personal_secret` (PBKDF2), flag `personal` nell'handshake, `Access::Unattended` senza popup,
  `store.rs` (personal.json, devices.json, 0600), UI (imposta/cambia/disattiva, I miei dispositivi, Salva come),
  avvio all'accesso nascosto (`tauri-plugin-autostart`, `--hidden`). La finestra parte invisibile e viene mostrata
  in `setup` salvo avvio con `--hidden`.
- e2e esteso: password personale giusta (Unattended) e sbagliata (rifiutata). Bug di test: lo script leggeva la
  password prima che l'host finisse di derivare il segreto (PBKDF2 lento in debug) → ora attende la riga.
- Test: 51 ok.

## 2026-10-08 — Test utente v0.5.0 e streaming
- Utente: accesso non presidiato ok ("Perfetto"); streaming che a volte si blocca.
- Analisi e correzioni (ADR 0022): buffer di riordino per le ritrasmissioni NACK, richieste di keyframe ripetute,
  limite IDR sull'host, niente frame skipping, guardia sulla coda del decoder, contatore risincronizzazioni.
- Misura locale (pattern, 15 s): 450 frame a 30,1 fps, 0 risincronizzazioni. Test: 53 ok.

## 2026-10-08 — Aggiornamenti in app
- Installata la 0.5.1 sul Mac (build locale). La release v0.5.1 su GitHub era ancora in costruzione quando
  l'utente non l'ha trovata (bozza nel repo privato).
- Richiesta utente: aggiornamenti tramite pulsante. Scelte: repo pubblico separato per le release; ok a generare
  la chiave di firma e salvarla nei secret. Creato il repository delle release precedente, pubblico (solo README).
  Generata chiave updater (password casuale), secret impostati, backup in `~/.tauri`. Implementato updater (ADR 0023).
  Build locale firmata verificata (`.app.tar.gz` + `.sig`).
- In attesa: l'utente deve creare il token `RELEASES_TOKEN` (fine-grained) per pubblicare sul repo pubblico.

## 2026-10-08 — Fase 5 (TURN), nome Kronos, tipo di connessione
- v0.6.0: build ok ma creazione release nel repo pubblico fallita ("target_commitish invalid": tauri-action usava lo
  SHA del repo privato). Corretto con `releaseCommitish: main`; la 0.6.0 non è stata pubblicata, si passa alla 0.7.0.
- Richieste utente durante la Fase 5: tipo di connessione esplicito (diretta / relay); nome "Kronos Remote Support" e
  icona nei colori Kronos (ADR 0025).
- TURN (ADR 0024): credenziali HMAC nel signaling (verificate contro `openssl`), consegnate per sessione;
  `relay_only` in `PeerSession`, `peer-poc --relay-only`; `ConnectionPath` dalle statistiche ICE (bug: gli ID dei
  candidati nelle statistiche hanno un prefisso → confronto per suffisso). Script coturn pronti, non eseguiti.
- VM: nessun EPEL attivo, coturn da `oracle-epel-release-el9`; RAM disponibile ~615 MB.

## 2026-10-08 — Minuti Actions esauriti, build nel repo pubblico, coturn in produzione
- Job del repo privato non avviati: "recent account payments have failed or your spending limit needs to be
  increased" (minuti gratuiti finiti; macOS 10x). Scelta utente: build nel repo pubblico (ADR 0026).
  Deploy key SSH read-only sul repo privato, secret nel repo pubblico, workflow `checks.yml` e `release.yml`
  solo manuali; workflow del repo privato resi manuali.
- Utente ha creato le regole OCI (TCP/UDP 3478, UDP 49160–49200). Deploy: coturn 4.18.0 da Oracle EPEL attivo,
  signaling con "TURN relay enabled", 3478/TCP raggiungibile dal Mac. RustDesk invariato. RAM disponibile ~555 MB.
- Test `peer-poc --relay-only` via server di produzione: percorso Relay, 30 fps, 0 risincronizzazioni,
  RTT ~44 ms. Da migliorare: apertura in relay-only lenta (~6,5 s contro ~0,6 s diretta).
- Richiesta utente: verificare avvio automatico sulla VM. Tutti `enabled` (signaling, caddy, coturn, rustdesk-hbbs/hbbr,
  firewalld), firewall permanente, dipendenze da `network-online.target`. Corretto: Caddy non si riavviava dopo
  un crash (`Restart=no`) e coturn solo su abort → `Restart=on-failure` per entrambi (override coturn in setup-vm.sh).
- Richiesta utente: nascondere l'IP del server nell'app distribuita. Nessun dominio per ora; non vuole vederlo nei
  messaggi d'errore (screenshot: "connecting to signaling server wss://<ip-con-trattini>.sslip.io/ws ... refused",
  errori causati dal redeploy delle 09:09 UTC). Aggiunto `privacy.rs` (redact + messaggi amichevoli). v0.7.1.
- Riavvio di prova della VM: prima annullato dall'utente per errore, poi autorizzato ("se serve riavvia").
- Riavvio di prova VM (09:12 UTC): online in ~70 s; signaling (TURN abilitato), caddy, coturn, rustdesk-hbbs/hbbr,
  firewalld tutti attivi da soli; health HTTPS, TCP 3478 e 21116 raggiungibili dal Mac.
- Icona 0.7.2: K Kronos + monitor con due frecce (richiesta utente). Release 0.7.1 saltata (0.7.2 la include) per
  non avere due release in parallelo che si contendono "latest".
- Utente: la 0.7.0 inviata a un altro Mac non si apre ("spostala nel Cestino"): Gatekeeper + quarantena su app non
  notarizzata. Workaround `xattr -dr com.apple.quarantine` aggiunto al README pubblico. Soluzione definitiva:
  Apple Developer Program (Developer ID + notarizzazione in CI) — decisione dell'utente.

## 2026-10-08 — Bug "Connessione in corso" bloccata e controllo Windows → Mac
- Bug 1 (utente, screenshot Windows): password errata / accesso non presidiato non attivo → interfaccia ferma su
  "Connessione in corso…". Causa: l'host chiudeva subito la sessione dopo il rifiuto (messaggio "denied" perso) e
  il viewer aspettava fino a 45 s. Fix: host attende fino a 2 s (`linger`), il viewer interrompe l'attesa quando
  il server chiude la sessione, timeout 15 s con password personale, pulsante **Annulla**, rete di sicurezza 90 s.
- Bug 2 (utente): da Windows non controlla il Mac; da Mac controlla Windows senza problemi. Prova sul Mac con
  `peer-poc --input-test`: la build nuova non aveva alcun permesso (firma ad-hoc diversa a ogni build). Aggiunti:
  log su file (`~/Library/Logs/tech.kronos.desktopremoto/`), segnalazione sull'host di controllo attivo / errori di
  iniezione (`InputSink::health`, `HostEvent::ControlActive/ControlFailing`), riquadro **Permessi macOS mancanti**
  con pulsanti che aprono il pannello giusto (`CGPreflightScreenCaptureAccess`, `AXIsProcessTrusted`).
- Tolto il TURN su TCP dalla configurazione (webrtc-rs lo ignora: "Skipping unsupported non-UDP TURN url").
- Dopo che l'utente ha concesso i permessi: `peer-poc --input-test` verso l'app sul Mac → log "has the permission to
  simulate input" e "sta controllando mouse e tastiera". Controllo del Mac confermato. Nuovo monitor principale
  5760x3240: primo frame dopo ~9 s (avvio cattura lento, da migliorare). Release 0.7.4.

## 2026-10-08 — Firma stabile macOS e prova di durata
- Utente: blocco dopo qualche minuto controllando un altro Mac da Windows; permessi da riapprovare a ogni
  aggiornamento, da risolvere su tutti i Mac. Chiesti log e dettagli del blocco.
- Prova di durata locale (`peer-poc --input-flood`, 7 min, mouse a 60 Hz): 12 597 frame a 30 fps, 0 risinc.,
  RTT stabile. Non riproduce il blocco (non include cattura reale, iniezione reale, UI Windows).
- Firma stabile (ADR 0027): certificato autofirmato, requisito designato stabile verificato. Primo tentativo CI
  fallito ("failed to resolve signing identity"); release 0.7.5 parziale eliminata; import manuale nel workflow.
- Release 0.7.5 ricostruita: tutti i job ok; il pacchetto macOS di CI ha lo stesso requisito designato della build
  locale (`certificate root = H"27397ac3…"`). latest.json con darwin-aarch64/x86_64, linux, windows.

## 2026-10-08 — Blocco con la finestra Parallels in secondo piano
- Utente: su Windows (Parallels) il viewer si blocca quando la finestra perde il focus e si torna al Mac.
- Ipotesi: WebView2 rallenta la pagina in secondo piano mentre il backend continua a spedire 30 fps → coda
  illimitata di frame verso la UI, al ritorno l'arretrato blocca l'interfaccia. Inoltre una connessione fallita
  (es. VM in pausa) lasciava la vista congelata.
- Fix (v0.7.6): controllo di flusso backend↔UI (`frames_consumed`, max 15 frame non confermati, poi scarto e
  ripartenza da keyframe quando la UI ha smaltito); su `Failed` la vista si chiude / la condivisione termina.
- Prova sul Mac: 30 fps con il nuovo meccanismo; finestra nascosta 60 s → al ritorno 30 fps, RSS ~100 MB.

## 2026-10-08 — Causa vera dei blocchi: sessioni legate al signaling
- Log Windows (Parallels) inviato dall'utente: la WebSocket di signaling cadeva ogni 60 s esatti (solo da Windows/
  Parallels; il Mac resta connesso → NAT di Parallels che chiude connessioni TCP inattive). Ogni caduta chiudeva
  **tutte le sessioni attive** (`online()` le possedeva e le chiudeva all'uscita): sessione 13 aperta 10:59:54,
  chiusa 11:00:54; sessione 8 10:25:49 → 10:26:49. La vista restava sull'ultimo frame ("bloccata").
- Fix (v0.7.7): sessioni possedute da `run()`, sopravvivono alle riconnessioni del signaling; ping WebSocket ogni 20 s;
  su PeerConnection Closed/Failed la vista si chiude e la condivisione termina.
- Prova: app viewer + host di prova, `systemctl restart signaling` a metà sessione → app riconnessa in 3 s, stream
  continuato a 30 fps. (L'host di prova peer-poc termina quando perde il signaling: è il tool, non l'app.)
- Errori TURN 403 nel log: coturn rifiuta permessi verso IP privati (denied-peer-ip), atteso.

## 2026-10-08 — Qualità adattiva alla banda (v0.7.8)
- Utente: abbassare la qualità quando la banda scarseggia.
- Misure OpenH264: con QP minimo 0 il rate control ignorava il bitrate (3,3 Mbit/s per obiettivo 1 o 0,3);
  con skip attivo scende a 0 fps. Soluzione: QP minimo 10 + frame rate deciso da noi (ADR 0028).
- Viewer → host `report` ogni secondo (pacchetti ricevuti/persi, RTT); regolatore AIMD lato host; UI "qualità ridotta".
- Trovato e corretto bug del buffer di riordino: con perdita costante i buchi attendevano 200 ms uno dopo l'altro →
  ritardo crescente e perdite che continuavano dopo la fine della perdita reale.
- Prove: 15 % perdita simulata 12 s → 0,25 Mbit/s 10 fps, ritorno a 4 Mbit/s 16 s dopo; relay TURN reale pulito:
  nessuna variazione, 29 fps, 0 risinc.; e2e locale ok; test workspace ok.

## 2026-10-08 — Tutti gli schermi insieme (v0.7.9)
- Utente: vedere i monitor contemporaneamente. Scelta: composizione lato host in un'unica immagine (ADR 0029).
- `CompositeCapturer` (un thread per monitor), voce "Tutti gli schermi" nel selettore, tela fino a 3840×2160.
- Prova reale sul Mac a due monitor: tela 3840×1660, disposizione corretta, 0 risinc. `capture-poc --list` ora
  stampa anche posizione e dimensione in punti dei monitor.
- 0.7.8 (qualità adattiva) pubblicata: CI e release ok.

## 2026-10-08 — CPU, RAM e rete nel viewer (v0.8.0)
- 0.7.9 (tutti gli schermi) pubblicata: CI e release ok; installata sul Mac dello sviluppatore.
- Utente: mostrare CPU, RAM e rete della sessione accanto a fps. Fatto (ADR 0030): traffico da statistiche di
  trasporto WebRTC, CPU/RAM con `sysinfo` (processo + figli), il partner invia il proprio uso ogni 2 s.
- Prova locale: host di prova riporta CPU 2,4 % / RAM 53 MB; traffico 1374 KiB ricevuti ≈ byte video. e2e ok.
- Prossimo: client "Quick access" senza installazione, solo condivisione.

## 2026-10-08 — Kronos Quick Support (v0.8.1)
- 0.8.0 pubblicata. Utente: WithSecure su Windows blocca l'installer 0.8.0 come sospetto → spiegato (non firmato +
  comportamento da software remoto); opzioni: esclusione, falso positivo, firma Authenticode (decisione utente).
- Quick access (scelte utente: tre sistemi, solo password + conferma): feature `quick-access` + `tauri.quick.conf.json`,
  identità effimera, niente file, niente tray/updater/autostart/password personale, backend rifiuta connessioni in uscita.
- Prova macOS: bundle firmato 13 MB, registrazione ok, password personale rifiutata, UI ridotta, nessun file in ~/Library.
- `svelte-check` si è bloccato una volta senza CPU (processi appesi); rilanciato da solo: 0 errori.
- CI: job Quick nel `release.yml` pubblico (exe, zip, AppImage); README pubblico aggiornato.

## 2026-10-08 — Finestre separate, appunti condivisi, più controllori (v0.9.0)
- 0.8.1 pubblicata con i 4 file Quick. Check falliti per un test CPU su Linux (sysinfo salta processi a CPU zero al
  primo campione): corretto il test.
- Utente: viewer in finestra separata; appunti condivisi (poi: "non solo testo, ma anche file"); più persone possono
  controllare lo stesso computer. Fatto (ADR 0032).
- Test e2e appunti in CI su due display Xvfb: primo giro fallito (display :99 già in uso, sessione non pronta dopo
  6 s), poi scoperto il limite ~64 KiB per messaggio → testo ed elenchi file a pezzi. Ora verde.
- Prova macOS con app di debug (`KRS_TEST_CONNECT`): finestra separata ok; corretti barra di scorrimento e finestra
  non in primo piano.

## 2026-10-08 — Correzioni 0.9.1
- Utente: pulsante di chiusura della connessione non funziona; in due su una macchina Windows "errore API" (su Mac ok).
- Cause: manca il permesso `core:window:allow-close` per chiudere la finestra viewer da JS; DXGI non consente due
  duplicazioni dello stesso monitor nello stesso processo. Fix: permesso + `close_view` esplicito; cattura condivisa
  tra sessioni (`stream::shared_capture`). Prova macOS: due viewer su cattura reale ~27 fps, 0 risinc.

## 2026-10-09 — Password personale che restava attiva (v0.9.2)
- Utente: rimossa la password personale, ci si continuava a connettere senza conferma.
- Causa: su macOS la web view (wry 0.57) non implementa `window.confirm` → restituisce false → "Disattiva" (e
  "Rimuovi" dispositivo) non facevano nulla. Il backend era corretto (host rifiuta senza segreto personale).
- Fix: conferma interna all'app (`askConfirm`); rimuovendo/cambiando la password personale si chiudono anche le
  sessioni aperte con essa (`Shared.unattended`), e una sessione autenticata mentre la password cambiava viene rifiutata.
- Ambiente: il progetto è in ~/Documents sincronizzata con iCloud ("Ottimizza spazio"): sorgenti e node_modules erano
  `dataless` → letture bloccate (timeout di git e svelte-check). L'utente ha scaricato la cartella; `target/` (38 GB)
  è anch'essa in iCloud.

## 2026-10-09 — Firma, avvio senza Terminale, installer Windows (v0.9.3)
- Utente: niente acquisti per ora (né Apple Developer né firma Windows). macOS: con la firma stabile basta
  "Apri comunque" in Impostazioni → Privacy e sicurezza (README pubblico aggiornato, Terminale solo di riserva).
  Windows: opzioni gratuite proposte (Microsoft Store con firma MSIX gratuita, SignPath se open source, esclusione AV).
- Utente: installer Windows interrotto con "Failed to kill Kronos Remote Support" (PC con WithSecure). Il controllo
  standard di Tauri usa il Restart Manager (RmShutdown forzato) e abortisce se un processo non si lascia chiudere.
  Fix: hook `NSIS_HOOK_PREINSTALL/PREUNINSTALL` (`src-tauri/windows/hooks.nsh`) che chiude i processi dell'app per nome
  (`taskkill /F /T`) e attende fino a 10 s prima del controllo standard.

## 2026-10-09 — Agente Windows per UAC e schermata di blocco (ADR 0033, WIP)
- Utente: poter inserire password nei popup di amministratore (UAC) su Windows; in Quick, se non si concede admin,
  proporre di partire con permessi utente.
- Fatto su ramo `wip/windows-agent`: crate `windesk` (inseguimento desktop), `agent` (servizio SYSTEM + agente in
  sessione utente + pipe locale protetta + client cattura/input), integrazione in `stream` (via `agent_product`) e
  nell'app (toggle app completa, elevazione Quick, comandi UAC, UI).
- Verifica in VM Parallels (autorizzata): servizio → agente in sessione console; cattura di un popup UAC reale;
  iniezione puntatore coordinate corrette; verifica reciproca pipe (owner Administrators accettato oltre a SYSTEM).
  `tools/agent-poc` per i test. CI verde (test/linux/windows), agente compilato con MSVC.
- Da completare prima del rilascio 0.10.0: prova dell'app installata vera; desktop sicuro oscurato/lock screen live.

## 2026-10-09 — 0.10.0 rilasciata e verificata su app installata (VM)
- Merge su main, tag v0.10.0, release CI ok (tutte le piattaforme). Installer x64 provato su Windows 11 ARM64
  (emulazione): app installata, `--install-service` installa il servizio che avvia l'agente nella sessione console
  (log `agent starting session=1 name=\\.\pipe\kronos-agent-remote-1`). VM poi ripulita (servizio, app, attività).
- Da provare dall'utente: catena completa con un peer reale (viewer connesso → controllo su un popup UAC), desktop
  sicuro oscurato e schermata di blocco.

## 2026-10-09 — Verifica desktop sicuro; robustezza agente (v0.10.1)
- Utente: "non mi ha fatto cliccare sul popup UAC". Verificato in VM col desktop sicuro ATTIVO
  (PromptOnSecureDesktop=1, poi ripristinato): l'agente cattura l'UAC sul **desktop sicuro oscurato** e l'input vi
  arriva — Esc inviato dall'agente ha ANNULLATO l'UAC (consent.exe sparito, notepad admin non avviato, desktop
  tornato a Default; `SetThreadDesktop(Winlogon) ok` nel log di debug). Mouse: coordinate corrette. Il clic specifico
  non ri-testato per un blocco file nella VM (il servizio riapre l'agente), ma usa lo stesso percorso di iniezione.
- Causa probabile del problema utente: sul PC controllato l'interruttore UAC non era attivo (o agente non ancora
  avviato), quindi cattura ferma e clic persi. Robustezza (v0.10.1): `agent_available` passa da 1ms a 300ms di attesa,
  così un agente appena avviato non viene mancato (niente ripiego sul locale). Rimosso il log di debug da `windesk`.
- Nota: cattura/input scelgono l'agente all'inizio della sessione; attivare l'UAC va fatto PRIMA di connettersi
  (o riconnettersi dopo).

## 2026-10-09 — UAC opt-out e pulsanti in evidenza (v0.10.2)
- Utente: pulsanti UAC/riavvio-admin arancioni e vistosi; entrambi opt-out.
- Quick Support (Windows, non elevato): all'avvio tenta da solo l'elevazione (UAC). "No" → continua con permessi
  utente. Pulsante "Riavvia come amministratore" arancione con pulsazione se si è continuato come utente.
- App completa (Windows): all'avvio, se il servizio non è installato e non è stato rifiutato prima, propone di
  installarlo (UAC). Scelta ricordata in `prefs.json` (`uac_agent_declined`) per non richiedere a ogni avvio; il
  pulsante arancione "Attiva" lo abilita comunque. `agent_available` già a 300ms (0.10.1).

## 2026-10-09 — Rete locale senza server (v0.11.0) e valutazione RustDesk
- Utente: aggiungere la scoperta in rete locale; valutare i server RustDesk per le reti diverse.
- Fatto: `transport::lan` (mDNS + signaling TCP diretto), integrazione nell'app (LAN prima del server, ID memorizzato
  per l'uso offline, sezione "In rete locale"). Test reali: scoperta tra due istanze, handshake WebRTC completo solo
  via LAN (trovato e corretto bug dei byte persi dopo l'Hello).
- RustDesk: hbbs/hbbr parlano il protocollo proprietario di RustDesk (protobuf su TCP/UDP), non signaling WebRTC né
  TURN: non riutilizzabili senza riscrivere il trasporto. I server pubblici RustDesk sono per i client RustDesk. Il
  nostro server (signaling + coturn) è già sulla stessa VM: nessun risparmio a passare a RustDesk.

## 2026-10-09 — Passaggio a Cloudflare (v0.12.0)
- Utente: server Oracle non utilizzabile per sicurezza, serve soluzione gratuita. Scelto Cloudflare (account gratuito).
- Signaling su Worker + Durable Object, pubblicato e verificato con PC reali. Cloudflare TURN richiede carta: in
  attesa di un TURN gratuito con credenziali fisse (ExpressTURN) da salvare come segreti del Worker.
- Richieste utente: password con almeno 5 cifre; nuova password a fine connessione. Fatto.
- Al cambio di ID (nuovo server) la password personale viene disattivata con avviso.

- TURN configurato: segreti Worker TURN_URL (turn:free.expressturn.com:3478?transport=udp), TURN_USERNAME,
  TURN_PASSWORD (piano gratuito ExpressTURN). Verifica relay-only via Cloudflare: percorso Relay, 29 fps, RTT medio
  74 ms, 0 risinc.

## 2026-10-09 — Nomi LAN, popup fine sessione, barra riordinata (v0.13.0)
- Richieste utente: hostname + nome per i dispositivi LAN; popup di fine sessione con durata; Attività a scomparsa;
  barra del viewer ad aree. Fatto (ADR 0036). Prova su Mac: popup "Sessione con <peer> terminata" + durata; barra a
  riquadri (Rete/Risorse/Risinc./Video). Corretto: chiusura dal server lasciava la vista congelata senza popup.
- Prossimo (richiesto): chat tra host e guest, poi versione 1.0.

## 2026-10-09 — Chat e versione 1.0.0
- Aggiunta chat testuale host/guest sul canale di controllo cifrato (ADR 0037), con pannello e non letti nel viewer e
  nel banner di condivisione. Verificata in entrambe le direzioni con peer-poc. Con questa funzione si rilascia la 1.0.0.

## 2026-10-12 — Barra laterale (ADR 0038)
- Utente: compatibilità con TeamViewer QuickSupport → spiegato che non è possibile (protocollo chiuso, nessuna API
  per client terzi); proposta di avvio del TeamViewer ufficiale rifiutata.
- Fatto: barra laterale stile TeamViewer (Supporto remoto, Dispositivi, Chat, Attività; in fondo Aggiornamenti, stato,
  versione). Aggiornamenti diventa una pagina al posto del popup. Quick Support con barra a sole icone.
- Verificato: `svelte-check` 0 errori, anteprima browser con IPC simulato. Non ancora provato nell'app compilata.
- Nota: iCloud aveva tolto dal disco 1339 file di `node_modules`/`.svelte-kit` (`svelte-kit sync` bloccato);
  risolto con `brctl download`.

## 2026-10-12 — Fix rete locale (v1.1.1)
- Utente: su alcuni PC "connessione in rete locale fallita: No route to host (os error 65)"; e "accetto la richiesta
  ma risulta rifiutata".
- Cause: (1) ID sessione LAN con bit 63 (> 2^53): la UI li arrotondava, il "Consenti" rispondeva a una sessione
  inesistente → scadenza dopo 30 s → "l'utente remoto ha rifiutato". Ora bit 52. (2) mDNS annuncia tutti gli
  indirizzi (VPN, Parallels, IPv6 link-local) e il viewer usava solo il primo. Ora li prova tutti (IPv4 privati prima,
  link-local scartati, 2 s ciascuno). (3) Fallimento LAN senza ripiego: ora riprova tramite server. (4) macOS:
  aggiunto `Info.plist` con NSLocalNetworkUsageDescription e NSBonjourServices.
- Verifica: checks.yml verde sul ramo fix/lan (nuovi test: ordine indirizzi, ID < 2^53, salto di indirizzo
  irraggiungibile). Rust non è installato su questo Mac: test solo in CI.

## 2026-10-13 — Revisione di sicurezza (v1.2.0, ADR 0039)
- Utente: prima di rendere il codice open source (per SignPath), revisione per dati sensibili e sicurezza.
- Revisione in tre parti (dati sensibili, autenticazione/signaling, superficie d'attacco host). Nessun segreto mai
  committato; nei documenti ci sono IP, percorsi e dettagli dell'infrastruttura da togliere prima della pubblicazione.
- Corretto (ADR 0039): servizio SYSTEM che eseguiva un file sostituibile dall'utente (ora copia in Program Files, con
  migrazione automatica); log SYSTEM in ProgramData attaccabili con junction; blocco tentativi aggirabile in
  parallelo e usabile per bloccare tutti; rete locale senza limiti; panico su esadecimale non ASCII; `device.key`
  leggibile; chat senza limiti; file degli appunti scritti con la condivisione spenta e cartella `/tmp` condivisa;
  overflow nella somma delle dimensioni; Worker senza limiti; azioni GitHub non fissate.
- Rischi residui accettati e voci ancora da fare: in ADR 0039 e in STATO.md.

## 2026-10-13 — Repository pubblico (v1.2.1, ADR 0040)
- Utente: spostare tutto sull'account GitHub aziendale e procedere con apertura del codice e SignPath.
- Documenti ripuliti (IP e chiavi della vecchia VM, percorsi, ID dispositivi, nomi degli account), aggiunto `LICENSE`
  (MIT, Kronos Informatica), sezioni README su firma del codice e privacy.
- Nuovo repository `KronosHub/Kronos-Remote-Support` creato da un solo commit (la cronologia resta nel repository
  privato). Workflow `checks.yml` (push, pull request, manuale) e `release.yml` nel repository stesso, con il
  `GITHUB_TOKEN`: niente più deploy key e token separato. Secret di firma caricati; checks verdi.
- 1.2.1: l'updater cerca prima nel nuovo repository e poi nel vecchio.
- Worker Cloudflare aggiornato in produzione e verificato con due peer (il primo `wrangler deploy` era finito su un
  account sbagliato: copia di prova da eliminare).
- Release 1.2.1: le build macOS si sono fermate su "Resource not accessible by integration" nel creare la release
  (`releaseCommitish` uguale al tag); release creata a mano e job rilanciati, ora `releaseCommitish` non è più
  impostato. `latest.json` con le note dal nuovo `CHANGELOG.md`, copiato come release del vecchio repository:
  le installazioni fino alla 1.2.0 trovano la 1.2.1 (verificato).
- Changelog nell'app (richiesta utente): `CHANGELOG.md` → note della release → l'app mostra solo le versioni più
  nuove di quella installata (dalla 1.2.2).

## 2026-10-14 — Risoluzione adattiva e viewer (v1.2.2, ADR 0041)
- Sfondo nero durante la sessione: misurato (x264, 1080p) e scartato, risparmio solo su keyframe e spostamento
  finestre; su Windows richiederebbe di cambiare lo sfondo dell'utente.
- Risoluzione ridotta con poca banda: 75 % sotto 0,8 Mbit/s, 50 % sotto 0,45, isteresi e intervalli minimi; nuovo
  encoder alla nuova dimensione e `StreamStarted` al viewer. Lo schermo dell'host non cambia mai.
- Viewer: canvas a tutta finestra con proporzioni mantenute, clic sulle bande nere ignorati; statistiche a larghezza
  fissa. checks.yml verde sul ramo; non ancora provato nell'app compilata.

## 2026-10-14 — Ripresa della cattura, tasti, host sveglio (v1.2.3, ADR 0042, 0043)
- Segnalazione: collegandosi a un Mac sulla finestra di accesso, dopo la password l'immagine resta ferma. Dal log
  dell'host: display 198 a 1920×1080 sulla finestra di accesso, display 199 a 5376×3360 dopo l'accesso; lo stream
  ScreenCaptureKit restava legato al display sparito e la sessione non si accorgeva della fine della cattura.
  Correzioni: delegato di stop e controllo del display su macOS, riavvio dello stream dalla sessione (stesso schermo
  o principale), duplicazione Windows che non termina sugli errori transitori, cattura condivisa terminata non
  riusata (con test).
- Tasti tenuti premuti: il viewer scartava le ripetizioni, ma su macOS e Windows i tasti simulati non si ripetono;
  ora inoltrate (scartate sugli host Linux, dove X ripete da sé).
- Mac in blocco schermo durante la sessione: asserzione IOKit contro lo stop del monitor e attività dichiarata a
  ogni input; su Windows `SetThreadExecutionState`.
- Statistiche: larghezza minima invece che fissa (i simboli ↓ ↑ · sono più larghi di 1ch e il testo veniva tagliato
  con i puntini), contorno giallo/rosso con soglie, "Resync per minuto"; puntatore a freccia.
- Toolchain Rust temporanea nella cartella di lavoro: clippy pulito su macOS e sulla cattura Windows; i test non
  linkano in locale (manca parte del toolchain Swift), girano in CI.

## 2026-10-14 — Clic sul Mac dopo il cambio di schermo (v1.2.4)
- 1.2.3 provata: la cattura riparte da sola passando dalla schermata di blocco e rientrando (log: display 205 →
  206 a 1920×1080 → 207 a 5376×3360).
- Però i clic non funzionavano più (il puntatore sì): enigo su macOS calcola la posizione dei clic con il display
  principale trovato alla creazione (`CGDisplay::main()`), sparito dopo lo scambio. Ora l'input ricrea enigo quando
  cambia l'area (cioè quando la cattura riparte su un altro schermo).
- "Resync per minuto": sempre visibile e ricalcolato con l'orologio reattivo della pagina (prima la cifra cambiava
  solo all'arrivo di un nuovo resync e restava ferma).
- Aperto: Invio remoto sulla schermata di accesso del Mac rifiutato come password errata.

## 2026-10-14 — Nitidezza, modificatori bloccati (v1.2.5)
- "Resync per minuto" fermo a 14: la finestra di controllo usciva da `onMount` prima di avviare l'orologio, quindi
  `now` restava all'apertura e i resync non scadevano mai.
- Blocco dopo uno screenshot (⌘⇧4) sul Mac di chi controlla: ⌘ e ⇧ inoltrati, rilascio preso dal sistema; sul Mac
  controllato restavano premuti. Ora il viewer confronta i flag di ogni evento mouse/tastiera con i tasti premuti e
  rilascia quelli spariti.
- Nitidezza (richiesta utente): massimo 2560×1600, soglie per pixel, limite a 1080p se la codifica è lenta, riduzione
  a media d'area con test. Test locali ora possibili con `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`.

## 2026-10-14 — Audio e HD (v1.3.0, ADR 0044)
- 1.2.5 provata: "Resync per minuto" e ⌘⇧ dopo lo screenshot funzionano (il Mac di chi controlla era rimasto alla 1.2.4).
- Pulsante HD: `HighResolution { enabled }`, il loop di codifica limita a 1080p di pixel quando è spento (subito,
  senza attendere gli intervalli), mantenuto nei riavvii della cattura.
- Audio: nuovo crate `audio` (cattura ScreenCaptureKit / WASAPI loopback, Opus con il crate `opus`, ricampionamento
  lineare, riproduzione cpal con coda e mascheramento delle perdite), canale `audio` non ordinato senza
  ritrasmissioni, pulsante "Audio". Prova da terminale non possibile (manca il permesso Registrazione schermo al
  terminale); riproduzione avviata correttamente.
- Il job Windows di checks.yml ora fa clippy e test di `audio` e `stream`: ha fatto emergere due avvisi clippy
  nell'agente Windows, corretti.
- Aggiornamenti: controllo all'apertura della sezione e ogni 4 ore.

## 2026-10-14 — Nome utente, blocco input, stato (v1.4.0, ADR 0045)
- Richieste utente: pallino verde/giallo/rosso accanto al tipo di connessione, blocco di mouse e tastiera del
  computer controllato, nome utente per entrambi, barra su due righe; "Resync per minuto" di nuovo solo se > 0.
- Nome: in `Proof`/`Accepted` dell'handshake, quindi solo dopo la password verificata; `clean_name` su entrambi i lati.
- Blocco: `input::block` (macOS event tap con marcatore sugli eventi di enigo, Windows hook di basso livello),
  Esc ×3 per riprendere il controllo; messaggi `BlockInput`/`InputBlocked`.
- Sessioni dell'host rimaste aperte dopo la chiusura dal viewer (log: niente `Bye`, niente `leave`, WebRTC sempre
  connesso): causa lato viewer da chiarire; aggiunto timeout di 20 s senza messaggi su entrambi i lati.
- CI: un avviso di codice inutilizzato su Linux e la stampa di peer-poc cambiata facevano fallire i test, corretti.

## 2026-10-14 — Avanzamento file e chat flottante (v1.5.0)
- Domanda utente sul limite del copia/incolla: 500 MB e 10.000 file per copia, testo fino a 1 MB.
- Barra di avanzamento con velocità: contatore sui chunk inviati e scritti, al massimo ogni 250 ms, velocità
  smussata; "finished" quando il contatore viene rilasciato (anche su errore o annullamento).
- Chat: lampeggio del pulsante con messaggi non letti; sul computer controllato la finestra principale non viene più
  portata davanti, si apre invece una finestrella di chat (capability estesa a `chat-*`); i messaggi scritti in una
  finestra compaiono nelle altre (`HostChatSent`).
- Regola dall'utente: release minori (x.y.Z) per le modifiche piccole.

## 2026-10-14 — Volume e qualità (v1.5.1)
- Audio provato dall'utente: funziona. Aggiunto lo slider del volume al posto di "Schermo intero" (si usa il
  pulsante della finestra).
- Più qualità senza banda in più a schermo fermo: bitrate massimo proporzionale ai pixel oltre il 1080p (fino a
  6 Mbit/s), keyframe periodico ogni 60 s invece di 10 s.

## 2026-10-14 — Interrompere i trasferimenti (v1.5.2)
- 1.5.1 includeva anche "Modifica/Salva" per il nome (richiesta arrivata mentre la release era in coda).
- ✕ accanto alla barra di avanzamento: `ClipboardShare::cancel_transfer` ferma l'invio (task annullato) e/o
  fa scartare al lettore il trasferimento in arrivo (`Notify`); il partner riceve `TransferCancelled` e fa lo stesso.

## 2026-10-15 — Invio sulla schermata di accesso
- L'utente conferma che l'Invio da remoto sulla schermata di accesso del Mac ora funziona: domanda chiusa in STATO.

## 2026-10-15 — Connessioni che cadevano (v1.5.3)
- Analizzato il log del Mac controllato: le sessioni venivano chiuse dal server quando il WebSocket del partner
  cadeva o si ricollegava (Cloudflare lo ricicla ogni 30–90 min), anche con la connessione diretta attiva.
- Il client ora ignora queste chiusure per le sessioni avviate (solo "peer left" conta); messaggio corretto
  sull'host quando il partner esce (ADR 0046). ADR 0045 rivisto.
- Log del viewer: conferma la sequenza (WebSocket perso → ricollegato → host chiude → viewer chiude per silenzio).
  Le due sessioni parallele erano un secondo "Connetti" con la prima finestra ancora aperta: ora "Connetti" porta in primo piano la finestra già aperta (richiesta dell'utente).

## 2026-10-15 — Immagini negli appunti (v1.5.4)
- Lo screenshot con ⌘⌃⇧4 non arrivava: gli appunti condivisi gestivano solo testo e file. Ora le immagini
  passano come PNG con `Manifest.image` e arrivano negli appunti come immagine (ADR 0047). Test di codifica e
  trasferimento; prova reale da fare tra due Mac e tra Mac e Windows.
- Release 1.5.4: il job Linux è fallito caricando `latest.json` ("Not Found" sull'aggiornamento dell'asset, corsa
  tra i job) e il file è rimasto con le sole voci Mac. Rilanciato il job Linux, poi aggiunte a mano le tre voci
  Windows con le firme `.sig` pubblicate (stessa struttura della 1.5.3): 11 piattaforme, URL tutti 200.

## 2026-10-15 — Computer senza monitor (v1.6.0)
- L'utente segnala sessioni chiuse dopo 2 s su un PC Windows e un Mac senza monitor (`no displays available`).
- Host: sessione aperta senza schermo (`ScreenUnavailable`, nuovo tentativo ogni 5 s); provato con un host senza
  permesso di registrazione: la sessione resta aperta e il viewer riceve il messaggio.
- macOS: schermo virtuale `CGVirtualDisplay` 1920×1080 quando non c'è nessuno schermo attivo; provato su questo Mac
  (creato e tolto). Da provare su un Mac davvero senza monitor. ADR 0048.

## 2026-10-15 — Monitor virtuale su Windows (v1.7.0)
- Richiesta: un .exe che crei un monitor virtuale 1080p su Windows, installabile e aggiornabile anche dall'app.
- Scelto Virtual Display Driver (MIT, firmato SignPath Foundation), scaricato e verificato in compilazione;
  `KronosVirtualMonitor.exe` lo installa con SetupAPI e lo imposta a 1920×1080@60 (ADR 0049). Scheda nella sezione
  Aggiornamenti; il programma viaggia nell'installer dell'app e da solo nella release.
- Controllato solo con clippy per Windows da qui; da provare su un PC Windows.

## 2026-10-15 — Online/Offline dei dispositivi (v1.7.1)
- Nuovo messaggio `presence` nel protocollo, nel Worker e nel server Rust, con limiti contro la scansione degli ID;
  etichetta Online/Offline nella lista dei dispositivi (ADR 0050).
- Worker provato in locale con `wrangler dev` (Node 26 di Homebrew: wrangler non parte con il Node 20 di nvm): un
  dispositivo online, richiesta troppo ravvicinata rifiutata, dispositivo uscito offline, 21 ID rifiutati.
- Worker pubblicato in produzione (account kronosweb.cloud) e verificato con la stessa prova.
- Domanda dell'utente su più di 20 dispositivi: la prima versione chiedeva solo i primi 20 (gli altri sarebbero
  risultati Offline). Ora gruppi di 20 a rotazione, con test.

## 2026-10-15 — Disconnetti che non arrivava (v1.7.2)
- Segnalazione: dopo Disconnetti il computer controllato è rimasto in modalità controllata. Causa trovata nel
  server: un ricollegamento di uno dei due dispositivi cancellava la sessione, quindi il `leave` successivo non
  arrivava più al partner. Ora la sessione resta (Worker e server Rust, test `leave_reaches_the_partner_after_a_reconnect`).
- `Bye` atteso prima di chiudere; OK sul resoconto chiude tutto (`end_session`). ADR 0051.
- Worker pubblicato (versione 7ecee978). Nei primi minuti il Durable Object ha continuato a cancellare le sessioni
  (codice vecchio ancora attivo: le WebSocket in ibernazione non si scollegano a un deploy); dopo, tre prove su tre
  in produzione: sessione, ricollegamento di chi controlla, `leave` → il partner riceve "peer left".

## 2026-10-16 — Condivisioni doppie verso lo stesso partner (v1.7.3)
- Segnalazione con schermata: il Mac controllato (app 1.7.0) mostrava quattro condivisioni attive verso lo stesso
  controllante, tutte in rete locale. Il viewer chiudeva già le sessioni vecchie verso lo stesso partner, l'host no.
- Ora l'host ferma le sessioni precedenti dello stesso partner quando una nuova supera l'autenticazione. Perché
  le vecchie siano rimaste vive (il controllo dei 20 s le avrebbe chiuse se il controllante fosse sparito) resta
  da capire con i log del controllante.

## 2026-10-16 — Cartelle dei dispositivi e Quick Support stabile (v1.8.0)
- Richieste: Quick Support con ID fisso e password per l'accesso non presidiato; cartelle in I miei dispositivi.
- Quick Support ora usa la sua cartella dati (ID fisso, segreto della password personale); l'accesso non presidiato
  vale finché la finestra è aperta (niente avvio automatico né barra). ADR 0052, rivede la 0031.
- Cartelle annidate (`groups.json`), sposta con menu, apri/chiudi salvato; eliminando una cartella il contenuto sale
  di un livello. Test in `store.rs`; interfaccia controllata con dati finti in Chrome headless.

## 2026-10-16 — Trasferimento file e resoconto a tempo (v1.8.1)
- Richieste: il popup di fine sessione si chiude dopo 30 s; pulsante "Trasferimento file" con interfaccia divisa,
  home dell'utente come cartella iniziale.
- Nuovo canale `fs` e modulo `stream::fs` (ADR 0053). Il test con due peer WebRTC reali ha trovato un caso: un
  annullamento arrivato a copia appena finita lasciava il file. Ora chi riceve scarta subito la copia annullata e
  non salva un `D` di una copia non più attesa; il test passa più volte di fila.
- Interfaccia controllata con dati finti in Chrome headless. Da provare tra due computer, anche Windows e Mac (permesso
  di accesso ai file su macOS).

## 2026-10-16 — Modalità Organizza per le cartelle (v1.8.2)
- Segnalazione: con il menu accanto a ogni dispositivo si rischiava di spostarlo per errore. Proposte tre soluzioni
  (Organizza, menu ⋯ con finestra, trascinamento); l'utente ha scelto Organizza.
- Fuori da Organizza la lista non sposta né modifica nulla; in Organizza selezione multipla, "Sposta in…" con
  conferma e Annulla per 10 s. ADR 0054. Solo interfaccia: backend invariato.
- Controllata con dati finti in Chrome headless.

## 2026-10-19 — Campo password invisibile sul Mac con monitor in stop (v1.8.3)
- Segnalazione: collegandosi a questo Mac dal portatile si vedeva lo sfondo ma non il campo della password; serviva
  disconnettersi e ricollegarsi.
- Causa dal log dell'host: a ogni primo collegamento "no monitor: sharing a virtual one". Il monitor in stop non è
  tra i display attivi, quindi l'host creava lo schermo virtuale (ADR 0048) mentre la schermata di blocco compariva
  sul monitor vero. Al secondo collegamento il monitor era acceso.
- Correzione (ADR 0055): monitor in stop riconosciuto e risvegliato, attesa fino a 5 s; schermo virtuale lasciato se
  un monitor vero torna attivo. Provato su questo Mac con `pmset displaysleepnow`: Asleep, poi On in 20 ms.
- Nota: gli strumenti locali in scratchpad erano stati in parte puliti dal sistema (manca `settings.toml` di rustup
  e cmake): servono `RUSTUP_TOOLCHAIN=stable-aarch64-apple-darwin` e cmake da `pip install cmake`
  con `CMAKE_POLICY_VERSION_MINIMUM=3.5`.
- Workflow di release: con la 1.8.2 due compilazioni avevano creato la release nello stesso secondo (i file Windows
  erano finiti in una seconda copia, spostati a mano). Ora un primo job crea la release come bozza, le quattro
  compilazioni caricano lì (`releaseId`) e un job finale la pubblica solo se `latest.json` ha tutte le 11 piattaforme.

## 2026-10-19 — Windows raggiungibile dopo il riavvio; esporta/importa dispositivi (v1.8.4)
- Segnalazione: dopo il riavvio di Windows, fermo sulla schermata di accesso, non ci si collegava. Causa: l'app
  parte solo all'accesso dell'utente; il servizio SYSTEM fa solo cattura e input.
- Il servizio ora avvia, quando nessuno è entrato, una copia dell'app senza finestre come SYSTEM con ID e password
  personale dell'utente; all'accesso lascia il posto all'app dell'utente ma, su richiesta dell'utente, senza
  interrompere la sessione in corso (ADR 0056). Il servizio va aggiornato una volta (UAC) perché esegue una copia
  protetta dell'app.
- Richiesta durante il lavoro: esportare e importare la lista dei dispositivi. File in Download, cifrato con
  password se contiene le password salvate (ADR 0057). Test in `devices_file.rs` e `store.rs`; interfaccia controllata
  con dati finti in Chrome headless.
- Senza macchina virtuale Windows: `agent` compila per Windows da qui (clippy pulito), il resto lo verificano i
  controlli su Windows di GitHub. Prima prova vera sul PC dell'utente.
- Segnalazione durante il lavoro: dopo lo stop del Mac che controllava, la finestra della sessione restava aperta
  con 0 kbit/s in entrambe le direzioni (nemmeno i ping uscivano): il ciclo della sessione era fermo su un'attesa.
  Protezione: invio dei messaggi di controllo con limite di 3 s, chiusura della connessione con limite di 5 s.
- Causa trovata nel log del Mac che controllava: la sessione era in rete locale; con lo stop si è chiuso il
  collegamento TCP di rete locale (serve solo ad avviare la sessione) e `pump_lan_signals` interrompeva il compito
  della sessione senza pulizia. Restava una sessione "fantasma": finestra aperta, Disconnetti senza effetto, nuovi
  collegamenti allo stesso dispositivo rimandati alla finestra morta. Ora la sessione sopravvive alla chiusura del
  collegamento di rete locale, e le sessioni il cui compito non esiste più vengono riconosciute e chiuse.
- Mac prima dell'accesso, prove sul Mac dell'utente (con il suo permesso, programma di prova installato e poi tolto):
  i permessi di schermo valgono per una copia `.app` con identificativo e firma dell'app; sulla schermata di login
  cattura e puntatore funzionano, tastiera e clic no. Funzione non fatta per il Mac (ADR 0056, sezione "E il Mac?").

## 2026-10-19 — Windows con Desktop remoto (v1.8.5)
- Segnalazione: server Windows senza monitor, gestito anche con RDP; collegandosi con Kronos dopo aver chiuso RDP
  "Failed to find DXGI output" e input rifiutato ("The parameter is incorrect"). Causa: la sessione utente era
  scollegata (niente schermo né input); con RDP aperto Kronos vedeva lo schermo della sessione RDP.
- Rileggendo il codice della 1.8.4: in quel caso il servizio avrebbe avviato l'host prima dell'accesso con lo stesso
  ID dell'app nella sessione scollegata. Corretto: l'host parte solo senza utenti in nessuna sessione. Messaggio
  chiaro al viewer quando la sessione è scollegata.

## 2026-10-20 — Trasferimento file bloccava l'app su Windows (v1.8.6)
- Segnalazione: su Windows, aprendo il trasferimento file l'app si bloccava del tutto. Causa: `open_files_window`
  era un comando sincrono che crea una finestra; su Windows Tauri esegue i comandi sincroni sul thread principale,
  che serve anche alla finestra nuova (stallo). Ora il comando è asincrono, come vanno create le finestre.
- Discusso il Microsoft Store: possibile per l'app completa con il suo installer EXE (serve la firma con un
  certificato riconosciuto: SignPath o certificato a pagamento), pubblico privato limitato agli account Microsoft
  personali; Quick Support resta sul download diretto. In attesa della firma.

## 2026-10-20 — Mouse spostato dopo aver staccato un monitor (v1.8.7)
- Segnalazione: controllando da Windows il Mac 160 809 053 e staccando il monitor in uso, video e tastiera
  funzionavano ma i clic finivano più in alto. Dal log del Mac: display 1 sparito, cattura ripresa sul display 7
  (ADR 0042). macOS ridispone gli schermi rimasti dopo il distacco: la posizione letta al riavvio della cattura
  poteva essere quella vecchia e non veniva più aggiornata, quindi l'area del mouse restava spostata.
- Ora l'host ricontrolla ogni 2 s la posizione dello schermo condiviso e, se cambia, aggiorna l'area dell'input.

## 2026-10-20 — Codifica video hardware (v1.9.0)
- Richiesta: testo sfocato rispetto a VNC; dai log, OpenH264 troppo lento a 2560×1440 e risoluzione ridotta a
  1920×1080. L'utente ha chiesto la codifica sul chip video, con attenzione al carico del sistema.
- Primo tentativo con chiamate dirette a VideoToolbox interrotto (filtro di sicurezza automatico); scelto con l'utente
  un FFmpeg minimo come ponte verso i codificatori hardware, con due patch (pacchetto subito, bitrate al volo) e uno
  strato C. Mac senza copie (CVPixelBuffer di ScreenCaptureKit direttamente al codificatore). ADR 0058.
- Misurato su questo Mac con uno strumento firmato come l'app (per il permesso di registrazione schermo): processore
  da 20,3 s a 1,2–1,6 s su 20 s, 22 → 29 fps, latenza 115 → 17 ms; decodifica WebCodecs verificata in Chrome.
- Windows (Media Foundation + swscale) compilato nei workflow su un ramo di prova; prima prova reale sul PC
  dell'utente.

## 2026-10-21 — Windows usato solo con Desktop remoto; GPU/CPU nella barra (v1.9.1)
- Segnalazione: VM Windows gestita via RDP non raggiungibile dopo il riavvio (anche con "Avvia all'accesso"), e non
  visibile dopo aver chiuso RDP. Dal codice: l'host prima dell'accesso copiava ID e password solo dall'utente alla
  console, mai presente su quella VM; e non si ritirava a un accesso RDP (due host con lo stesso ID).
- Corretto; in più, su richiesta dell'utente, opzione "Computer usato solo da remoto" chiesta all'attivazione
  dell'accesso non presidiato: il servizio sposta la sessione RDP scollegata sulla console (come `tscon`), così
  Kronos la vede. Spenta di default: su un PC con monitor lascerebbe il desktop sbloccato (ADR 0059).
- Richiesta: indicare GPU o CPU accanto alla risoluzione. L'host lo manda in `StreamStarted` (campo facoltativo).
- Push e workflow rifiutati (403): l'account GitHub in uso non ha più i permessi sul repository pubblico.

## 2026-10-21 — Trasferimento file: nomi già presenti e ordinamento (v1.9.2)
- Richiesta: chiedere se sovrascrivere o creare una copia quando il file esiste già; ordinare l'elenco per nome,
  creazione, modifica ecc. Prima si creava sempre "nome (2)" senza chiedere.
- Fatto (ADR 0053, aggiornamento): domanda in base all'elenco della destinazione, sostituzione che non perde il
  vecchio elemento se qualcosa va storto; ordinamento con intestazioni cliccabili e menu "Ordina per".
- Test: unitario (sovrascrittura di file e cartella) e due peer WebRTC (sovrascrittura nei due sensi); interfaccia
  provata con dati finti in Chrome headless (dialogo e ordinamento per data di creazione).

## 2026-10-21 — Leggibilità con uno schermo più grande (v1.9.3)
- Richiesta: testo più leggibile quando lo schermo del viewer è più grande di quello del computer controllato.
  Studio: il browser ingrandiva con un filtro bilineare (testo sfocato); tre strade (risoluzione dell'host adattata
  alla finestra, ingrandimento nitido, modalità di dimensione). L'utente ha scelto le ultime due ed escluso la prima (ADR 0060).
- Fatto: renderer WebGL 2 con bicubico Catmull-Rom e pixel più vicino, menu Adatta / Intero ×N / Pixel reali.
- Test: shader provato in Chrome headless con un frame 4×2 (blocchi esatti in Intero, transizione morbida in
  Adatta, nessun ingrandimento quando si riduce); svelte-check e build puliti. Da provare nell'app (WKWebView,
  WebView2) con una sessione vera.

## 2026-10-21 — Risoluzione adattata alla finestra (v1.9.4)
- L'utente ha riammesso la strada 1 dello studio, solo con "Computer usato solo da remoto" e come voce facoltativa
  del menu; ha chiesto l'opzione anche sul Mac (ADR 0061).
- Fatto: messaggi `ResolutionAdjustable` / `MatchResolution`, cambio di modalità su Windows e macOS con ripristino
  a fine sessione, schermo virtuale del Mac con più modalità.
- Test: scelta della modalità (unitari), messaggi (formato), cambio reale su uno schermo virtuale di questo Mac;
  Windows solo compilato.
- Richiesta successiva: versione 2.0 con meno RAM e CPU.

## 2026-10-21 — Versione 2.0 ottimizzata
- Misure: a riposo già leggera di CPU; in sessione il costo è nelle copie dei fotogrammi sull'host. La 1.9.3 usava
  ~500 MB di memoria grafica nel viewer (canvas WebGL grande quanto lo schermo). Prova in WebKit: WebGL con
  `texImage2D` è il disegno più leggero, la texture fissa suggerita dall'analisi è peggio (scartata).
- Fatto: gruppi A e B dello studio più NASM (ADR 0062). Test unitari e d'integrazione verdi; nuovi test per la pipe
  dell'agente e per lo `Shrinker`.

## 2026-10-21 — Aggiornamento MSI da remoto (v2.0.1)
- Segnalazione: aggiornando da remoto un PC Windows la sessione cadeva e l'installazione restava ferma. Dalla foto
  dell'utente: richiesta UAC per `…-installer.msi`, cioè PC installato con l'MSI; il permesso veniva chiesto dopo
  la chiusura dell'app. Ora viene chiesto prima (ADR 0023, aggiornamento 2.0.1).

## 2026-10-29 — Seconda revisione di sicurezza e pulizia (v2.1.0)
- Richiesta: analizzare il codice, pulirlo, alleggerirlo e cercare falle. Quattro analisi in parallelo (rete e
  password, privilegi Windows, canali dati e app, pulizia), ogni risultato ricontrollato nel codice.
- Trovati e corretti (ADR 0063): MITM possibile per il server di segnalazione con una seconda negoziazione; limite
  della password personale aggirabile con tentativi in parallelo; escalation a SYSTEM dal Trasferimento file prima
  dell'accesso a Windows; "solo da remoto" che portava sulla console la sessione di un altro utente; download che
  accettava file non chiesti; più problemi medi e minori.
- Scelte dell'utente: niente file prima dell'accesso e sessione chiusa all'accesso (ma ID/password anche da utenti
  non amministratori), "solo da remoto" impostazione del computer, appunti spenti di default senza contenuto
  precedente, opzioni appunti/file sull'host, via `apps/signaling`, file grandi da dividere più avanti.
- Test: fmt, clippy, 31 gruppi di test e l'e2e sul Worker in locale verdi sul Mac; agente e monitor virtuale
  compilati per Windows da qui, l'app Windows solo in CI. Un test del Trasferimento file è fallito cinque volte e poi
  è tornato verde senza modifiche al codice: da tenere d'occhio.
- `cmake` installato con Homebrew (serve a ricompilare Opus).

## 2026-10-30 — Prove della 2.1.0 sulla VM
- Release in bozza (`draft_only`, nuovo ingresso di `release.yml`) e prove sulla VM Parallels: installazione sopra la
  1.8.1 e avvio (flag DLL ok), servizio alla revisione 4 con copia dei file come utente, "solo da remoto" (scrive
  il file solo elevato; senza permessi rifiutato), MSI tenuto aperto (scrittura e cancellazione rifiutate, msiexec
  legge). Monitor virtuale con collegamento piantato: niente scritto altrove, ma l'installazione falliva
  (`remove_file` su una giunzione): corretto con `remove_dir`.
- L'utente ha provato la schermata di accesso: dover ricollegarsi dopo l'accesso è scomodo. Ora la sessione continua
  se accede lo stesso utente di ID e password, si chiude solo se accede un altro (ADR 0063).
- Spostare il tag `v2.1.0` (push forzato) è stato bloccato dai permessi: serve l'utente.- Poi: dopo l'accesso mancavano appunti e Trasferimento file (sessione ancora sul processo SYSTEM), e dopo un logout
  la sessione cadeva senza mostrare la schermata di accesso. L'utente ha scelto il ricollegamento automatico
  (stile TeamViewer) invece di far fare i file al processo SYSTEM con l'identità dell'utente.- Prova: dal logout alla schermata di accesso ok. Dall'accesso al desktop no: sulla VM "Avvia all'accesso" era
  spento, l'app dell'utente non partiva e il PC restava offline. Ora l'host aspetta l'app (30 s) o tiene la sessione;
  messaggio "ricollegamento in corso" nella finestra; consiglio di attivare l'avvio all'accesso.

## 2026-11-03 — Pubblicazione della 2.1.0
- Ultimi commit della 2.1.0: al logout o allo spegnimento di Windows l'app dell'utente avvisa subito i partner
  (`WM_ENDSESSION`, poi da `RunEvent::Exit` perché Tauri chiude il processo prima), che si ricollegano solo con la
  password personale; il viewer dice dopo 4 s di silenzio che il computer controllato non risponde.
- CHANGELOG: data al 2026-11-03 e riga sull'avviso ai partner. `security-2.1` unito in `main`, tag `v2.1.0`
  spostato sul commit finale, `release.yml` senza `draft_only`.

## 2026-11-11 — Mac mini senza monitor: immagine verde e ridotta
- Segnalazione: Mac mini M2 (macOS 26.3) senza niente collegato, "solo da remoto": desktop in un quarto della
  finestra, verde, mouse che non segue. Il log mostra `display=3` 1920×1080 e nessuno schermo virtuale: macOS
  tiene un display di ripiego contato come monitor vero.
- Qui non riproducibile: lo schermo virtuale catturato con VideoToolbox (con e senza copia) e OpenH264 è corretto.
  Preparato `~/Downloads/kronos-diagnosi` (capture-poc + script), ma l'utente non può fare prove ora.
- Scelta: con "solo da remoto" e nessuno schermo integrato lo schermo virtuale diventa principale e gli altri lo
  duplicano (ADR 0064); provato qui con `--take-over`. Log con i dati di ogni schermo.
- Richiesta dell'utente: pulsante "Scarica i log" (zip in Download), messo in Aggiornamenti.
- `cargo test -p stream --test file_manager` fallisce anche senza le modifiche (peer WebRTC locali, 30 s).
- 2.1.1 pubblicata (con monitor per job su richiesta dell'utente). Sul Mac mini lo schermo virtuale viene creato ma
  l'immagine resta verde: lo zip dei log dice `macos x86_64`, versione Intel sotto Rosetta. Con il dmg Apple Silicon
  funziona. Qui la versione Intel sotto Rosetta va bene: il guasto è dell'insieme Rosetta + Mac senza monitor.
- 2.1.2: l'updater porta l'app Intel su Apple Silicon alla versione nativa (`sysctl.proc_translated`), provato il
  rilevamento con un programmino compilato per le due architetture.

## 2026-11-11 — Preferenze e risoluzione dello schermo virtuale
- 2.1.2 pubblicata.
- Richiesta: scelta della risoluzione dello schermo virtuale, Aggiornamenti trasformato in Preferenze, mockup chiaro/scuro.
- Mockup sul canvas "Kronos Preferenze — mockup": A (pagina a sezioni, chiaro e scuro) e B (schede, risoluzione a
  riquadri). L'utente ha scelto A e lo spostamento di nome, avvio e permessi nelle Preferenze.
- Fatto: `virtual_size` nelle preferenze e nella sessione, tema Sistema/Chiaro/Scuro, pagina Preferenze (ADR 0065).
  Provata l'app in sviluppo (identificatore `.dev`) in chiaro e in scuro; test e clippy puliti.
- Mockup della schermata principale (chiaro, scuro con schermo condiviso). L'utente ha scelto la schermata principale
  nuova e le Preferenze B (a schede): implementate, viste nell'app in sviluppo, release 2.2.0.

## 2026-11-11/12 — Release 2.2.0 e runner Ubuntu
- Prima esecuzione della release: Apple Silicon fallito al caricamento (`Not Found` cancellando un asset, gara tra
  build parallele su `latest.json`), Linux fermo per 40 min su `apt-get`. Rilanciati i job: Apple Silicon a posto,
  Linux di nuovo fermo.
- Causa dal log: il DNS dei runner non risolveva `azure.archive.ubuntu.com`, `archive.ubuntu.com`,
  `security.ubuntu.com` (gli altri nomi sì). Correzione: tentativi a tempo, poi sorgenti riscritte verso
  `mirrors.edge.kernel.org` e `mirror.math.princeton.edu`. Primo tentativo di correzione caduto subito per `bash -e`
  della shell di GitHub (`set +e` nel secondo).
- Nuova esecuzione con la correzione: tutto verde, 2.2.0 pubblicata (Latest) alle 15:41 UTC.
- I `checks` della 2.2.0 fallivano su `cargo fmt --check` (`service.rs`, `session.rs`): formattato.

## 2026-11-12 — 2.2.1: appunti, barra, accesso non presidiato
- `checks` di nuovo verdi dopo `cargo fmt`.
- Richieste: appunti accesi di default, poter nascondere i dati della barra lasciando il pallino, riga Accesso
  non presidiato più gradevole. Tre proposte su una pagina (interruttore, riquadro di stato, compatta con menu):
  scelta la C. Fatto tutto (ADR 0066), svelte-check e `cargo check` puliti.
- Barra del viewer: dal pallino cliccabile si è passati, con l'utente, a una barra in vetro che si ritira nel
  pallino dopo 30 s, pannello al passaggio, puntina, "Ripristina barra" che parte dal pannello; poi la chat a
  cassetto con linguetta. Pagine di esempio pubblicate e ritoccate molte volte (bordi doppi, pallino non
  centrato di 1 px per il bordo, sfocatura non ritagliata dal `clip-path` in Chrome, chiusura in due tempi per
  un ritardo ereditato). Implementato nell'app (ADR 0067); controllato con screenshot di Chrome headless solo
  sulle pagine di esempio, non nell'app.
- Chat: linguetta trascinabile (`chatTabY`), chat fissata (`chatPinned`) che restringe lo schermo; le proporzioni e
  il mouse erano già corretti (immagine adattata e centrata, coordinate calcolate sull'immagine).
- Finestra di controllo provata in Chrome headless con Tauri simulato (`__TAURI_INTERNALS__` finto, eventi
  `service` inviati a mano): trovati e corretti il campo della chat ristretto da `field-sizing`, il vetro chiaro
  grigio sul nero, "In attesa…" sotto la barra, il pannello vuoto con le animazioni ridotte.
- 2.2.1 pubblicata (checks verdi, release al primo colpo, Linux senza blocchi apt).
- Prova della 2.2.1 dell'utente: barra bloccata che copriva lo schermo (nelle prove no; deciso comunque che lo
  schermo stia sempre sotto la barra aperta), riquadro vuoto dopo il pallino su Mac (WebKit non ritaglia il
  `backdrop-filter` con il `clip-path`). Costruito `shot`, screenshot con `WKWebView`, e un decodificatore finto
  nel banco di prova. Chat che si ritira dopo 30 s e linguetta più visibile, prima sulla pagina di esempio.
- 2.2.2 pubblicata.
- 2.2.2 pubblicata. Richiesta: vedere tutti gli schermi con la loro posizione (c'era già, ADR 0029, nascosto in un
  menu) e passare tra le app a tutto schermo del Mac controllato. Pagina di esempio "Schermi e Spazi" (mappa con
  solo i numeri dopo il primo giro: le scritte uscivano dai monitor piccoli). Provato su questo Mac che Ctrl+→
  simulato come fa enigo cambia Spazio. Implementato (ADR 0068); in WebKit la mappa sovrapponeva i Retina
  (pixel contro punti): aggiunte le dimensioni in punti. Corretto il nome nelle Preferenze (form in colonna).
- 2.2.3 pubblicata. Prova dell'utente: Mission Control non funziona dall'app; tolto dall'interfaccia.
- 2.2.4 pubblicata (Spazi senza Mission Control).

## 2026-11-13 — 2.3.0: risoluzione del partner
- Richiesta: da un portatile, gli schermi ad alta risoluzione si vedono minuscoli; scegliere la risoluzione del
  computer controllato, anche senza HiDPI, ripristinata prima di disconnettersi. La base c'era (ADR 0061, solo
  "solo da remoto" e adattata alla finestra). Pagina di prova interattiva con menu, avviso sull'host e sequenza
  di disconnessione; per chi è davanti al computer scelta l'opzione 1 (sempre, con avviso e Ripristina).
- Implementato (ADR 0069): messaggi `DisplayModes`/`SetResolution`, elenco filtrato, risoluzione dell'utente
  ricordata, ripristino prima del `Bye` (al massimo 3 s), file per il ripristino dopo un crash, menu nella barra,
  banner sull'host. Elenco letto dal vero su questo Mac (5K); il cambio non provato qui per non toccare lo
  schermo dell'utente.
- Primo giro di `checks` rosso: `tools/peer-poc` non gestiva i nuovi eventi (non compilato in locale); corretto. Un
  fallimento occasionale di `file_manager` in locale, ripetuto verde. 2.3.0 pubblicata (release al primo colpo).

## 2026-11-13 — 2.3.1: menu Risoluzione ridotto
- Prova dell'utente: decine di voci, e 1920×1080 normale e HiDPI danno lo stesso risultato. Ora una voce per
  dimensione in punti (la normale; HiDPI solo se unica) e solo le dimensioni comuni; il 5K di questo Mac passa da
  19 a 5 voci.
- 2.3.1 pubblicata (controlli e release al primo colpo).

## 2026-11-16 — Ctrl+Alt+Canc, etichette della barra, proposte di icona
- Ctrl+Alt+Canc verso Windows: evento `secure_attention`, `SendSAS` dall'agente SYSTEM con la policy
  `SoftwareSASGeneration` accesa e poi ripristinata; senza servizio il partner risponde perché no (ADR 0070).
  `input` compilato e clippy pulito per `x86_64-pc-windows-msvc`; da provare sulla VM.
- Etichette dei pulsanti della barra: la regola `.viewer.chat-open .vbar .lbl` le toglieva sempre con la chat aperta
  (chat fissata = sempre solo icone su quel computer). Ora `barCompact` le toglie solo se la prima riga va a capo.
- Icona: 4 proposte, varianti della C e della C4 nel canvas Design; scelta C4.4 con bordo arancio molto sottile,
  misure rigenerate con `tauri icon` (ADR 0071).
- Pubblicata la 2.3.2 (release in CI tutta verde, `latest.json` con 11 piattaforme). L'app ha visto l'aggiornamento
  qualche minuto dopo la pubblicazione (cache di GitHub su `releases/latest/download`).
- Prova sulla VM: Ctrl+Alt+Canc non partiva. L'agente era `kronos-agent.exe` 2.1.0 (copia protetta del servizio,
  rinnovata solo a cambio di `SERVICE_REVISION`) e chiudeva la pipe sull'evento sconosciuto. 2.3.3: revisione 5,
  evento mandato solo ad agenti aggiornati, menu tastiera (Controllo, Blocca input, Ctrl + Alt + Canc) al posto dei
  pulsanti nella barra, come chiesto dall'utente.
- Pubblicata la 2.3.3 (release in CI tutta verde, `latest.json` con 11 piattaforme).
- Con la 2.3.3 e il servizio aggiornato: l'agente registrava "Ctrl+Alt+Del sent" ma non succedeva nulla, e dopo
  l'invio la sessione diventava lenta. Prova sulla VM: `SendSAS` da SYSTEM in sessione 0 avvia `LogonUI.exe`, dalla
  sessione 1 no. 2.3.4: helper `--send-sas` lanciato in sessione 0 dall'agente.
- Reattività (ADR 0072): video a 60 fps quando la codifica è hardware (software resta a 30), movimenti del mouse
  inviati subito con 4 ms di distanza minima. Nella 2.3.4 insieme alla correzione di Ctrl+Alt+Canc.
- Pubblicata la 2.3.4 (release in CI tutta verde, `latest.json` con 11 piattaforme).

## 2026-11-16 — 2.3.5: schermata di sicurezza, ritardo con Windows, statistiche grafiche
- Ctrl+Alt+Canc con la 2.3.4: il comando arrivava ma si vedeva il desktop fino al primo clic. Prova in locale sulla
  VM con l'esempio `secure_desktop` (cross-compilato con mingw-w64): la duplicazione DXGI su Winlogon non manda
  fotogrammi finché nulla cambia. Fotogramma GDI subito dopo il cambio di desktop: menu catturato per intero.
- Barra delle statistiche: mockup A–D, scelta B rivista (fps a colori su scala 30/60, pastiglia GPU/CPU, CPU
  allineate). Pannello del pallino: P1 con l'arco dei fotogrammi di P3, azioni su tre colonne (ADR 0074).
- Sfarfallio della barra ogni secondo: due istanze dell'app (installata e di sviluppo) si rimandavano la stessa
  immagine degli appunti; hash dell'ultima immagine e riga del trasferimento ritardata. Il vetro resta.
- Ritardo di ~1 s solo con host Windows: code piene tra agente, pipe e cattura condivisa. Slot con l'ultimo
  fotogramma e agente che cattura solo dopo `FrameDone` (ADR 0073). Da misurare sulla VM.
- Pubblicata la 2.3.5 (release in CI tutta verde, `latest.json` con 11 piattaforme).

## 2026-11-16 — 2.3.6: memoria condivisa per i fotogrammi dell'agente
- Prova della 2.3.5: ritardo minore ma visibile e ~5 fps sulla VM; notebook Windows a 30 fps ma senza il secondo
  schermo; Ctrl+Alt+Canc nero la prima volta. Tendina della tastiera ancora stretta: `.screens-pop` veniva dopo
  `.keys-pop` con la stessa specificità.
- Misure sulla VM con esempi cross-compilati: cattura ~50 ms, riduzione ~31 ms, pipe 30–90 ms per fotogramma
  (mio legge a 4 KB). Memoria condivisa: 30 → 73 fps sul percorso agente → app (ADR 0075).
- Secondo schermo del notebook: elencato bene, ma sceglierlo non faceva nulla. Nei log del notebook nessuna traccia
  del cambio: il messaggio non partiva. Il menu Schermi è renderizzato accanto a `.screens-anchor`, e il gestore
  `pointerdown` "clic fuori" lo chiudeva prima del clic (dalla 2.2.3; il pannello del pallino funzionava). Per
  sicurezza `describe` usa il rettangolo del monitor se la modalità non si legge.
- Pubblicata la 2.3.6 (release in CI tutta verde, `latest.json` con 11 piattaforme).

## 2026-11-17 — 2.3.7: testo leggibile con poca banda
- USB inoltrato: valutato (usbip-win2 firmato per Windows; sul Mac servono permessi Apple a pagamento), scartato.
- Collegati al Mac mini via internet: 946×532, 1–10 fps, latenza 1,1–1,4 s, resync 29–40/min. Log del Mac mini:
  qualità adattiva in altalena 250 kbit/s ↔ 5 Mbit/s e 63 cambi di risoluzione in 30 minuti, ognuno con keyframe.
- Misure PSNR con OpenH264 e VideoToolbox (FFmpeg compilato in locale, decodifica con ffmpeg perché OpenH264 legge
  solo il baseline): a risoluzione piena il testo regge già a 1 Mbit/s. Risoluzione fissa, tetto dopo la
  congestione, keyframe meno frequenti, ritocco a schermo fermo (ADR 0076).
- ↓ a 6–7 Mbit/s con video a 0,3: nettop conferma il traffico reale; nei report del viewer pochi pacchetti "ricevuti"
  perché i doppioni sono scartati. Causa: NACK predefiniti ogni 100 ms senza limite. Simulazione con gli interceptor
  veri: 11 ritrasmissioni per perdita, 2 con il nostro generatore. Tutto nella 2.3.7.
- Su richiesta dell'utente: minimo 10 fps, sotto quella soglia risoluzione a piccoli passi (5 %), e lo stesso quando
  CPU o GPU non reggono; pulsante HD arancione da attivo. La 2.3.7 già in compilazione è stata annullata (bozza e tag
  cancellati, mai pubblicata) e rifatta con tutto.
- Pubblicata la 2.3.7 (release in CI tutta verde, `latest.json` con 11 piattaforme).

## 2026-11-24 — 2.3.8: cursore del partner
- Richiesta: il cursore sopra il video era sempre una freccia. L'host ora guarda la forma del puntatore ogni 100 ms
  e la manda al viewer (ADR 0077). `NSCursor.currentSystemCursor` funziona ancora su macOS 27 (prova in Swift).
- VM: `schtasks /it` restava "In coda" (la VM è a batteria); serve un'attività con `-AllowStartIfOnBatteries`
  (`Register-ScheduledTask`). `cursor_probe` nella sessione utente: freccia riconosciuta come `default`, i 14
  cursori di sistema disegnati (I-beam a inversione nero). VM ripulita e spenta.
- Su richiesta: sulla schermata Ctrl+Alt+Canc sempre la freccia (desktop di input non apribile o non "Default").
  La 2.3.8 già in compilazione è stata annullata (bozza e tag cancellati, mai pubblicata) e rifatta.
- Pubblicata la 2.3.8 (release in CI tutta verde, `latest.json` con 11 piattaforme).

## 2026-11-27 — 2.4.0: comando da terminale
- Richiesta: usare l'app da terminale con un comando che mostri ID, password e conferma di connessione. Scelte
  dell'utente: nome `kronos-remote`, il comando si aggancia all'app aperta (altrimenti la avvia), installazione con
  un pulsante nelle Preferenze. Aggiunte durante il lavoro: proporre il monitor virtuale quando serve, e `m` anche
  sul Mac (lì diventa "Computer usato solo da remoto", lo schermo virtuale non si installa). ADR 0078.
- Prove sul Mac: con l'app 2.3.8 installata aperta, le copie di prova si scontravano con l'istanza singola (socket
  fisso in `/tmp` per identificativo); usate due build con `TAURI_CONFIG` e identificativi `tech.kronos.krstesta`/`b`.
  Trovato e corretto: il resoconto di fine sessione mostrava la finestra e l'app avviata dal comando non usciva.
- Su richiesta: verificato sulla VM Windows il riavvio con "Avvia all'accesso" e la schermata di accesso senza
  nessuno collegato (ADR 0078, ultima sezione). Mac: resta non fattibile (ADR 0056), e il Mac dell'utente ha
  FileVault attivo.

- Segnalazione: con un partner Windows il cursore non si vedeva. Windows dà il puntatore per nascosto senza mouse
  collegato; l'host mandava `none`. Ora freccia dall'host e `none` → `default` nel viewer (ADR 0077, aggiornamento).

## 2026-11-30 — Risoluzione immediata e schermo virtuale sempre attivo (Mac)
- Richiesta: il cambio di risoluzione dello schermo virtuale costringeva a disconnettersi; lo schermo virtuale
  dovrebbe restare anche ad app chiusa. Era la risoluzione fissa delle Preferenze (ADR 0065), letta solo
  all'inizio della sessione; lo schermo `CGVirtualDisplay` muore con il processo.
- Fatto: comando `VirtualSize` alle sessioni; processo di sfondo `--virtual-display` avviato da un LaunchAgent,
  interruttore nelle Preferenze (ADR 0079). Un driver DriverKit vero richiederebbe un entitlement di Apple.
- Prove con l'esempio `always_on`: creazione, ridimensionamento al volo, riconoscimento da un altro processo,
  ripristino dopo un cambio da un altro processo. Interruttore e LaunchAgent da provare sul Mac mini.
- Richiesta: aprire un collegamento verso un'altra macchina dalla CLI. `kronos-remote connect` e `c` (ADR 0080).
  Provato con due copie di prova: trovati e corretti l'ID confrontato con gli spazi ("327 551 921") e stdin bloccato
  dal ciclo interattivo quando `c` legge la password da una pipe.
- Pubblicate la 2.4.1 e la 2.4.2 (checks e release in CI tutti verdi, `latest.json` con 11 piattaforme).

## 2026-12-04 — Requisiti minimi di sistema
- Domanda: dove scaricare l'app e su quali sistemi parte. Trovato che il bundle macOS dichiarava 10.13 (predefinito
  di Tauri) mentre la cattura richiede macOS 14: impostato il minimo a 14.0, requisiti nel README (ADR 0081).
- Pubblicata la 2.4.3 (checks e release verdi, `latest.json` con 11 piattaforme; minimo 14.0 verificato nei pacchetti Mac).
