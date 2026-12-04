# Stato del progetto

**Ultimo aggiornamento:** 2026-12-04
**Fase corrente:** v2.4.3 (macOS 14 dichiarato come minimo, requisiti nel README; ADR 0081) — v2.4.2 (collegamento verso un altro computer da `kronos-remote`; ADR 0080) — v2.4.1 (risoluzione dello schermo virtuale subito, schermo virtuale sempre attivo sul Mac; ADR 0079) — v2.4.0 (comando da terminale `kronos-remote`; ADR 0078) — v2.3.8 (cursore con la forma di quello del partner; ADR 0077) — v2.3.7 (risoluzione piena con poca banda, tetto dopo la congestione, ritocco a schermo fermo, barra a larghezze fisse; ADR 0076) — v2.3.6 (fotogrammi dell'agente in memoria condivisa, schermata Ctrl+Alt+Canc senza nero, schermi Windows tolleranti; ADR 0075, 0070) — v2.3.5 (Ctrl+Alt+Canc visibile subito, cattura "vince l'ultimo" e agente a ritmo, statistiche grafiche; ADR 0070, 0073, 0074) — v2.3.4 (Ctrl+Alt+Canc dalla sessione 0, 60 fps con codifica hardware, mouse immediato; ADR 0070, 0072) — v2.3.3 (servizio aggiornato per Ctrl+Alt+Canc, menu tastiera; ADR 0070) — v2.3.2 (Ctrl+Alt+Canc verso Windows, etichette della barra, nuova icona; ADR 0070, 0071) — v2.3.1 (menu Risoluzione con le sole dimensioni comuni, senza doppioni HiDPI; ADR 0069) — v2.3.0 (risoluzione del partner scelta da chi controlla, ripristinata prima di disconnettersi; ADR 0069) — v2.2.4 (Spazi senza Mission Control) — v2.2.3 (Spazi del Mac e mappa degli schermi del partner; ADR 0068) — v2.2.2 (schermo sotto la barra, pallino che si richiude su Mac, chat che si ritira da sola; ADR 0067) — v2.2.1 (barra del viewer in vetro che si ritira nel pallino, chat laterale, appunti accesi alla connessione, accesso non presidiato compatto; ADR 0066, 0067) — v2.2.0 (nuova schermata principale, Preferenze a schede, risoluzione fissa dello schermo virtuale, tema chiaro/scuro; ADR 0065) — v2.1.2 (app Intel su Apple Silicon aggiornata alla versione nativa; ADR 0064) — v2.1.1 (schermo virtuale principale sul Mac solo da remoto, Scarica i log; ADR 0064) — v2.1.0 (seconda revisione di sicurezza e pulizia; ADR 0063) — v2.0.1 (aggiornamento MSI approvabile da remoto; ADR 0023) — v2.0.0 (ottimizzata: fotogrammi condivisi senza copie, timer e thread ridotti, NASM; ADR 0062) — v1.9.4 (risoluzione del computer controllato adattata alla finestra con "solo da remoto", anche sul Mac; ADR 0061) — v1.9.3 (ingrandimento nitido con shader WebGL, modalità Adatta / Intero / Pixel reali; ADR 0060) — v1.9.2 (trasferimento file: sovrascrivi o crea una copia, ordinamento; ADR 0053) — v1.9.1 (GPU/CPU accanto alla risoluzione; Windows usato solo con Desktop remoto, opzione "Computer usato solo da remoto"; ADR 0059) — v1.9.0 (codifica video hardware: VideoToolbox, Media Foundation; Mac senza copie; ADR 0058) — v1.8.7 (il mouse segue lo schermo condiviso quando gli schermi vengono ridisposti) — v1.8.6 (Trasferimento file non blocca più l'app su Windows) — v1.8.5 (Windows con Desktop remoto: niente host prima dell'accesso se un utente è collegato altrove, messaggio sulla sessione scollegata) — v1.8.4 (Windows raggiungibile prima dell'accesso, ADR 0056; esporta/importa i dispositivi, ADR 0057) — v1.8.3 (monitor in stop risvegliato invece dello schermo virtuale; ADR 0055) — v1.8.2 (modalità Organizza per spostare i dispositivi nelle cartelle, con Annulla; ADR 0054) — v1.8.1 (Trasferimento file a due pannelli, canale `fs`; resoconto che si chiude dopo 30 s; ADR 0053) — v1.8.0 (cartelle in I miei dispositivi; Quick Support con ID fisso e password personale; ADR 0052) — v1.7.3 (una sola condivisione per partner sul computer controllato) — v1.7.2 (Disconnetti arriva sempre al computer controllato, OK sul resoconto chiude tutto; ADR 0051) — v1.7.1 (Online/Offline nei dispositivi salvati; ADR 0050) — v1.7.0 (monitor virtuale su Windows: `KronosVirtualMonitor.exe` e sezione Aggiornamenti; ADR 0049) — v1.6.0 (schermo virtuale sul Mac senza monitor, sessione che resta aperta senza schermo; ADR 0048) — v1.5.4 (immagini negli appunti condivisi; ADR 0047) — v1.5.3 (le sessioni non cadono più quando il server di segnalazione perde un partner; ADR 0046) — v1.5.2 (✕ per interrompere i trasferimenti di file) — v1.5.1 (volume dell'audio, bitrate proporzionale ai pixel fino a 6 Mbit/s, keyframe ogni 60 s, niente pulsante Schermo intero) — v1.5.0 (barra di avanzamento dei file con velocità, chat che lampeggia e finestrella di chat sul computer controllato) — v1.4.0 (nome utente, blocco input del partner, pallino di stato, barra su due righe, chiusura delle sessioni mute; ADR 0045) — v1.3.0 (audio del computer controllato su Mac e Windows, pulsante HD, controllo aggiornamenti periodico; ADR 0044) — v1.2.5 (nitidezza: fino a 2560×1600, riduzione a media d'area; modificatori rilasciati; resync per minuto corretto) — v1.2.4 (clic sul Mac dopo il cambio di schermo, resync per minuto dinamico) — v1.2.3 (cattura che riparte dopo la schermata di accesso/blocco, ripetizione tasti, computer controllato sempre sveglio, statistiche colorate; ADR 0042, 0043) — v1.2.2 (risoluzione ridotta con poca banda, viewer a tutta finestra, statistiche a larghezza fissa; ADR 0041) — v1.2.1 (codice pubblico su `KronosHub/Kronos-Remote-Support`, ADR 0040) — v1.2.0 (revisione di sicurezza prima dell'apertura del codice, ADR 0039) — v1.1.1 (fix rete locale: tutti gli indirizzi, ripiego sul server, ID sessione compatibili con JS) — v1.1.0 barra laterale stile TeamViewer (ADR 0038) — v1.0.0 (chat tra host e guest, ADR 0037; prima release stabile) — v0.13.0 (nomi LAN, popup fine sessione, barra riordinata; ADR 0036) — v0.12.0 (signaling su Cloudflare, ADR 0035) — v0.11.0 (collegamento in rete locale senza server, ADR 0034) — v0.10.0 (agente Windows UAC/lock screen, ADR 0033) — v0.9.3 (installer Windows chiude l'app prima di aggiornare) — v0.9.2 (fix disattivazione password personale) — v0.9.1 cattura condivisa, fix Disconnetti — v0.9.0: finestra separata per sessione, appunti condivisi (testo e file), più controllori (ADR 0032)

## Fatto
- 2.4.3 (pubblicata 2026-12-04, `latest.json` con 11 piattaforme, `LSMinimumSystemVersion` 14.0 verificato nel
  `.dmg` e nello zip di Quick Support): `bundle.macOS.minimumSystemVersion = "14.0"` (prima `LSMinimumSystemVersion` 10.13 di Tauri, binario
  `minos 11.0`, ma ScreenCaptureKit con `macos_14_0`); requisiti dei tre sistemi nel README (ADR 0081)
- 2.4.2 (pubblicata 2026-11-30, `latest.json` con 11 piattaforme): `kronos-remote connect <ID o nome> [--personale]` e `c` in modalità testo aprono un
  collegamento verso un altro computer (ADR 0080). Provato con due copie di prova sul Mac
- 2.4.1 (pubblicata 2026-11-30, `latest.json` con 11 piattaforme): risoluzione dello schermo virtuale del Mac cambiata subito dalle
  Preferenze anche durante una connessione (`HostCommand::VirtualSize`), e **schermo virtuale sempre attivo**
  tenuto da un LaunchAgent che avvia l'app con `--virtual-display` (`always_on.rs`, `create_always_on`,
  `set_size`, `always_on`, ADR 0079). Provato solo con `capture --example always_on` su questo Mac (schermo
  integrato: lì l'interruttore non compare). Clippy, test e svelte-check puliti (`file_manager` fallisce anche
  senza le modifiche, in locale); Windows da compilare in CI
- 2.4.0: modalità testo (ADR 0078): `cli.rs` con server locale nell'app (`cli.json`, token, righe JSON, `publish`
  da `service::emit`), client con `--cli` (aggancio o avvio con `--cli-owned`, domande s/n, `p i d m q`), monitor
  virtuale proposto su Windows senza schermi, `remote_only` con `m` sul Mac, pulsante "Comando da terminale" nelle
  Preferenze (`cli_command_status`, `install_cli_command`). Provato sul Mac con due copie di prova. Verificato sulla
  VM il riavvio: host prima dell'accesso in 1 s, app dell'utente dopo l'accesso con "Avvia all'accesso", host di
  nuovo in linea alla schermata di accesso con l'utente disconnesso. Da provare: comando su Windows (console),
  installazione del comando su Mac e Windows
- 2.3.8 (pubblicata 2026-11-24, `latest.json` con 11 piattaforme): cursore del partner (ADR 0077). L'host manda `ControlMsg::Cursor` a ogni cambio
  (`stream::cursor`: Windows parole chiave CSS per i cursori di sistema e PNG per gli altri, macOS PNG 2x da
  `currentSystemCursor`; Linux no); il viewer applica `session::cursor_css` al canvas mentre controlla; freccia sul desktop sicuro di Windows. Provato con
  `examples/cursor_probe` sul Mac e sulla VM (sessione utente); valore CSS verificato in WebKit. Da provare dal vivo.
- 2.3.7 (pubblicata 2026-11-17, `latest.json` con 11 piattaforme): prima gli fps (`fps_for`, minimo 10), poi la risoluzione a passi del 5 % (`scale_for` sotto 450 kbit/s;
  encoder lento: `SLOW_ENCODE` 100 ms giù, `FAST_ENCODE` 80 ms su, al posto del limite a 1080p), tetto all'85 % del
  bitrate della congestione per 60 s, keyframe al più uno al secondo, `REFINE_PASSES` a schermo fermo (ADR 0076,
  0041 superata); barra con "Qualità ridotta" e "Resync/min" su due righe e larghezze fisse. Esempio
  `codec/examples/refine.rs` (PSNR con FFmpeg per VideoToolbox). Generatore NACK al massimo 2 richieste per pacchetto
  (`transport::nack_generator`, `session::interceptors`): il predefinito rispediva ogni perdita ~11 volte con 1 s di
  RTT (`tests/nack_storm.rs`), da qui il ↓ a 6–7 Mbit/s con video a 0,3. Da provare con il Mac mini via internet
- 2.3.6 (pubblicata 2026-11-16, `latest.json` con 11 piattaforme): pixel dell'agente in una sezione condivisa in sola lettura per l'app (`StartCapture.shared_memory`,
  `Reply::SharedFrame`, `SharedFrames`/`SharedFramesView`; sulla VM 30 → 73 fps sul solo trasferimento; ADR 0075),
  `SERVICE_REVISION` 8; GDI per 1,5 s dopo un cambio di desktop (`PRIMER_WINDOW`, ADR 0070); menu Schermi che si
  chiudeva al `pointerdown` prima del clic (il menu è fratello di `.screens-anchor`, bug dalla 2.2.3); `describe` non
  fa più fallire l'elenco degli schermi se la modalità di un monitor non si legge, e l'host registra gli schermi
  offerti; menu tastiera con la regola `.screens-pop.keys-pop`. Da provare: fps e ritardo sulla VM, cambio di schermo
  sul notebook con due monitor (cattura dall'agente mai provata su un monitor secondario)
- 2.3.5 (pubblicata 2026-11-16, `latest.json` con 11 piattaforme): fotogramma GDI subito dopo ogni cambio di desktop e GDI di riserva se DXGI non si apre (Ctrl+Alt+Canc
  visibile senza clic, verificato sulla VM con l'esempio `secure_desktop`; ADR 0070). Cattura condivisa con uno slot
  per iscritto e agente a ritmo (`paced`, `Request::FrameDone`) contro il ritardo di ~1 s con host Windows (ADR
  0073), `MAX_FRAMES_IN_FLIGHT` 12, `SERVICE_REVISION` 7. Statistiche grafiche nella barra e nel pannello del
  pallino, azioni su tre colonne, appunti che non rimandano la stessa immagine (sfarfallio) (ADR 0074). Da provare
  sulla VM: ritardo degli input dopo l'aggiornamento del servizio
- 2.3.4 (pubblicata 2026-11-16, `latest.json` con 11 piattaforme): 60 fps con encoder hardware (`encoder_max_fps`, software a `SOFTWARE_MAX_FPS` 30), mouse senza attesa
  del frame (`MOVE_GAP_MS` 4), `MAX_FRAMES_IN_FLIGHT` 30 (ADR 0072); l'agente manda Ctrl+Alt+Canc avviando `--send-sas` come SYSTEM in sessione 0 (dalla sessione
  dell'utente Windows ignora `SendSAS`; verificato sulla VM), `SERVICE_REVISION` 6 (ADR 0070). Da capire: rallentamento
  della sessione dopo l'invio segnalato con la 2.3.3
- 2.3.3 (pubblicata 2026-11-16, `latest.json` con 11 piattaforme): `SERVICE_REVISION` 5 e `SECURE_ATTENTION_REVISION` (l'agente vecchio chiudeva la pipe sull'evento nuovo:
  sulla VM era ancora la 2.1.0); menu tastiera nella barra con solo Controllo, Blocca input e Ctrl + Alt + Canc
  (ADR 0070). Da provare sulla VM dopo aver aggiornato il servizio
- 2.3.2 (pubblicata 2026-11-16, `latest.json` con 11 piattaforme): pulsante **Ctrl+Alt+Canc** per partner Windows
  (`InputEvent::SecureAttention`, `input::sas` con `SendSAS` dall'agente SYSTEM e policy `SoftwareSASGeneration`
  accesa solo per la chiamata, `ControlMsg::SecureAttentionFailed`; ADR 0070). Etichette della barra del viewer
  nascoste solo quando non stanno su una riga (`.vbar.compact`, prima sparivano sempre con la chat aperta).
  Nuova icona C4.4 con bordo arancio sottile, tutte le misure rigenerate (ADR 0071). Ctrl+Alt+Canc da provare su un PC
  Windows aggiornato (desktop, schermata di blocco, UAC aperto)
- 2.3.1 (pubblicata 2026-11-13, `latest.json` con 11 piattaforme): `resolution::offered` con una voce per dimensione in punti (normale prima di HiDPI), solo `COMMON_POINTS`
  se ce ne sono almeno due, altrimenti 6 distribuite; menu senza gruppo HiDPI (ADR 0069, aggiornata)
- 2.3.0 (pubblicata 2026-11-13, `latest.json` con 11 piattaforme): `ControlMsg::DisplayModes`/`SetResolution`, `ScreenMode`, `resolution::modes`/
  `offered`/`restore_all`, `resize::user_mode`/`set_mode`, file `resolution-changed` per il ripristino dopo un
  crash, `restore_before_leaving` nel viewer prima del `Bye`, menu Risoluzione nella barra, banner con Ripristina
  sull'host (ADR 0069). Test, clippy e svelte-check puliti; Windows compilato solo per `capture`. Esempio
  `cargo run -p capture --example list_modes`
- 2.2.4: tolto il pulsante Mission Control / Visualizzazione attività (ADR 0068, aggiornamento)
- 2.2.3: `ControlMsg::Displays.os`, `DisplayInfo.x/y/area_width/area_height`, pulsanti degli Spazi (`moveSpace`,
  eventi `Key` come da tastiera), menu degli schermi con mappa ed elenco, righe nel pannello; nome nelle
  Preferenze su una riga (ADR 0068). Da provare con un Mac controllato con app a tutto schermo e più monitor
- 2.2.2: `.bar-space` sempre quando la barra è fuori, barra a 4 px, pannello del pallino senza `backdrop-filter`
  (WebKit), chat che si ritira dopo 30 s (`armChatRetract`), linguetta più grande con scritta (ADR 0067)
- 2.2.1 (pubblicata 2026-11-12, `latest.json` con 11 piattaforme): barra del viewer in vetro (`.vbar`), nascosta dopo 30 s nel pallino (`.blob`, pannello con dettagli e
  azioni), puntina `viewBarPinned`, chat a cassetto con linguetta (`.vchat`), variabili `--g-*` per i due temi
  (ADR 0067); `run_viewer` con appunti accesi e riga Accesso non presidiato con menu ⋯ (ADR 0066). Da provare
  nell'app compilata: animazioni, puntina, chat con messaggi a chat nascosta, tema chiaro
- 2.2.0: schermata principale rifatta (I miei dispositivi), **Preferenze** a schede al posto di Aggiornamenti; `Prefs.virtual_size`, comandi `virtual_size`/`set_virtual_size`,
  `StreamConfig.virtual_size`, `virtual_display::SIZES`; tema con `data-theme` (ADR 0065). Pubblicata 2026-11-11
  (`latest.json` con 11 piattaforme). Da provare la risoluzione fissa sul Mac mini
- CI: apt sui runner Ubuntu con tempi massimi e mirror di riserva fuori da ubuntu.com (`scripts/apt-install.sh`, in
  `release.yml` lo stesso codice in linea perché il workflow viene da `main` e il checkout dal tag)
- 2.1.2 (pubblicata 2026-11-11): `updates::updater` con `target("darwin-aarch64")` e stessa versione accettata se
  `sysctl.proc_translated` (Intel sotto Rosetta); la vera causa del verde sul Mac mini era la versione Intel (ADR 0064)
- 2.1.1 (pubblicata 2026-11-11): `VirtualDisplay::take_over` (gli altri schermi duplicano quello virtuale,
  che diventa principale) con `remote_only` su un Mac senza schermo integrato; `virtual_display::log_displays`;
  schermo principale da `CGMainDisplayID`; comando `export_logs` e pulsante **Scarica i log** (Aggiornamenti);
  `capture-poc --cg --virtual-display --take-over --copy` (ADR 0064)
- 2.1.0: seconda revisione di sicurezza (ADR 0063): niente rinegoziazione (MITM dal server), tentativi di password
  personale contati dall'inizio e ricontrollati prima di `Accepted`, blocco per partner della password temporanea,
  scadenze sulle sessioni non autenticate, rete locale solo da indirizzi locali; Windows: niente file prima
  dell'accesso e sessioni chiuse all'accesso, "solo da remoto" come impostazione del computer (`SERVICE_REVISION` 4),
  file dell'utente letti come l'utente, DLL da System32, cartella del monitor virtuale protetta, MSI tenuto aperto;
  download solo dei nomi chiesti, nomi riservati, marchio di quarantena; appunti spenti di default e opzioni
  dell'host. Pulizia: tolti `apps/signaling` (e2e sul Worker in locale), `tools/agent-poc`, file VM, vecchio
  endpoint di aggiornamento
- 2.0.0: `Frame.data` in `Arc`, una copia nella cattura Windows, pipe dell'agente senza spostamenti, `Shrinker`,
  statistiche solo sui nostri processi, controlli schermo macOS con CoreGraphics, canvas WebGL limitato, timer
  dell'interfaccia sospesi, tokio a 4/2 thread, cache delle preferenze, log senza mDNS, NASM nelle release (ADR 0062)
- 1.9.4: `ResolutionAdjustable` / `MatchResolution`, `capture::resolution` (Windows `ChangeDisplaySettingsExW`,
  macOS `CGConfigureDisplayWithDisplayMode`), `stream::resize` con ripristino, voce "Risoluzione adattata";
  "solo da remoto" anche sul Mac; schermo virtuale del Mac con più modalità (ADR 0061)
- 1.9.3: renderer WebGL 2 nel viewer (`lib/video-renderer.ts`, bicubico Catmull-Rom o pixel più vicino) e menu
  Adatta / Intero ×N / Pixel reali (`viewZoom`); canvas dimensionato dallo script (ADR 0060)
- 1.9.2: trasferimento file con domanda Sovrascrivi / Crea una copia (`FsMsg::Upload.replace`, `replace_with`) e
  ordinamento per nome, tipo, dimensione, modifica, creazione (`FsEntry.created`); ADR 0053 aggiornato
- 1.9.1: `StreamStarted.hardware` (GPU/CPU nella barra del viewer); host prima dell'accesso con i file copiati
  anche da una sessione RDP e ritirato a qualunque accesso; opzione `remote_only` (domanda all'attivazione
  dell'accesso non presidiato su Windows) con cui il servizio sposta la sessione RDP scollegata sulla console
  (`--to-console`, `WTSConnectSessionW`); `SERVICE_REVISION` 3 (ADR 0059). Da provare sulla VM dell'utente
- 1.9.0: FFmpeg minimo (`tools/ffmpeg`, patch per bassa latenza e bitrate al volo), `codec::VideoEncoder` con
  `new_encoder` (hardware, poi OpenH264), strato C `crates/codec/native/hwenc.c`, cattura nativa sul Mac
  (`Frame.native`), FFmpeg compilato e messo in cache nei workflow Mac e Windows (ADR 0058). Da provare su Windows
- 1.8.5: host prima dell'accesso solo senza utenti in nessuna sessione (`other_user_session`, `SERVICE_REVISION` 2);
  messaggio al viewer se la sessione Windows è scollegata (`session_disconnected`)
- 1.8.4: host prima dell'accesso su Windows (`--logon-host`, avviato dal servizio come SYSTEM con ID e password
  personale copiati dall'utente, si ritira all'accesso senza chiudere le sessioni; `SERVICE_REVISION` e "Aggiorna"
  del servizio; ADR 0056). Esporta/importa "I miei dispositivi" (`devices_file.rs`, file cifrato PBKDF2 + AES-256-GCM
  con le password salvate; ADR 0057). Sessione in rete locale non più "fantasma" dopo lo stop del computer che
  controlla. Mac prima dell'accesso: provato, non fattibile (tastiera bloccata sulla schermata di login). Da provare
  sul PC Windows: riavvio, collegamento, accesso
- 1.8.3: `virtual_display::monitors()` (On/Asleep/None con `CGGetOnlineDisplayList`), `KeepAwake` e attività
  utente prima di scegliere lo schermo, attesa di 5 s del monitor in stop, schermo virtuale lasciato quando un monitor
  vero torna attivo (ADR 0055)
- Workflow di release: bozza creata una volta sola, compilazioni che caricano lì, pubblicazione finale dopo il
  controllo di `latest.json` (prima due compilazioni potevano creare due release)
- 1.8.2: modalità Organizza in I miei dispositivi (selezione multipla, anche per cartella; finestra "Sposta in…";
  barra Annulla per 10 s); tolto il menu di spostamento sempre visibile (ADR 0054)
- 1.8.1: `stream::fs` (canale `fs`: elenco, nuova cartella, copia nei due sensi con cartella nascosta e nomi liberi,
  annullamento), finestra `files-<sessione>` (`FileManager.svelte`), test con due peer WebRTC reali; resoconto di fine
  sessione chiuso dopo 30 s (ADR 0053)
- 1.8.0: `groups.json` e `SavedDevice.group`, albero con cartelle annidate e chiudibili; Quick Support con cartella
  dati propria (ID fisso) e password personale, attiva finché è aperto (ADR 0052)
- 1.7.3: host con una sessione per partner (`HostCtl.partner`): una nuova sessione autenticata dallo stesso
  partner ferma le precedenti, come già faceva il viewer (1.5.3)
- 1.7.2: server (Worker e Rust) che non dimentica le sessioni quando un dispositivo si ricollega, `Bye` atteso
  prima di chiudere, comando `end_session` dall'OK del resoconto (ADR 0051)
- 1.7.1: presenza dei dispositivi salvati (`ClientMessage::Presence`, al massimo 20 ID e una richiesta ogni 10 s per
  connessione; `Registered.features`), etichetta Online/Offline; Worker e server Rust aggiornati (ADR 0050)
- 1.7.0: `tools/virtual-monitor` (KronosVirtualMonitor.exe: Virtual Display Driver 25.7.23 incluso, impostazioni
  1920×1080@60, SetupAPI, si eleva da solo; `status`/`install`/`uninstall`), incluso nell'installer Windows e
  pubblicato da solo; sezione Aggiornamenti: Installa/Aggiorna/Rimuovi (ADR 0049)
- 1.6.0: `capture::virtual_display` (CGVirtualDisplay, 1920×1080, condiviso tra le sessioni e tolto con l'ultima);
  host senza schermo: `ScreenUnavailable` al viewer, sessione aperta, nuovo tentativo ogni 5 s (ADR 0048)
- 1.5.4: immagini negli appunti (`Change::Image`, PNG sul canale `files` con `Manifest.image`; il ricevente la
  mette negli appunti come immagine); lettura degli appunti solo quando il contatore di sistema cambia (ADR 0047)
- 1.5.3: `SessionClosed` dal server ignorato per le sessioni già avviate, tranne "peer left"; host: `PartnerLeft`
  per il messaggio giusto; connettersi a un dispositivo già aperto porta in primo piano la sua finestra (ADR 0046)
- 1.5.2: trasferimento dei file interrompibile da entrambi i lati (`TransferCancelled`: chi invia smette, chi
  riceve cancella i file parziali); 1.5.1 includeva anche "Modifica/Salva" per il nome utente
- 1.5.1: slider del volume (guadagno nella riproduzione, valore ricordato), bitrate massimo per dimensione
  (`rate::max_bitrate_for`, tetto 6 Mbit/s), keyframe periodico a 60 s, tolto "Schermo intero" (ADR 0041)
- 1.5.0: avanzamento dei trasferimenti di file (`files::ProgressReporter`, eventi `Transfer` in entrambe le finestre),
  pulsante Chat che lampeggia, finestra di chat flottante `chat-<session>` sul computer controllato (sempre in primo
  piano, in alto a destra, senza rubare il focus; cronologia tenuta dal backend). Da provare sul campo
- 1.4.0: nome utente nell'handshake (dopo la verifica della password), blocco dell'input del partner (tap HID macOS,
  hook LL Windows, Esc ×3 per riprenderlo), pallino di stato, barra a due righe, sessione chiusa dopo 20 s senza
  messaggi dal partner (ADR 0045). Da provare sul campo
- 1.3.0: audio dell'host (ScreenCaptureKit / loopback WASAPI → Opus 48 kHz 64 kbit/s → data channel non ordinato →
  riproduzione con coda di 60 ms), pulsante "Audio" spento di default e nascosto su Linux (ADR 0044); pulsante "HD"
  (off = massimo 1080p); aggiornamenti controllati all'apertura della sezione e ogni 4 ore. Da provare sul campo
- 1.2.5: stream fino a 2560×1600 con soglie per pixel e limite a 1080p sui computer lenti, riduzione a media
  d'area (ADR 0041, aggiornamento); il viewer rilascia ⌘⇧⌃⌥ non più premuti (scorciatoie locali come ⌘⇧4);
  orologio anche nelle finestre di controllo ("Resync per minuto" cala davvero)
- 1.2.4: sul Mac i clic restano validi dopo la schermata di blocco/accesso (enigo ricreato quando cambia l'area);
  "Resync per minuto" sempre visibile e calcolato sugli ultimi 60 s. Verificato dal log che la ripresa automatica
  della cattura della 1.2.3 funziona (display 205 → 206 sulla schermata di blocco → 207 dopo l'accesso)
- 1.2.3: la cattura riparte da sola se si ferma (Mac: display sostituito uscendo dalla finestra di accesso; Windows:
  errori della duplicazione allo sblocco), ripetizione dei tasti tenuti premuti, host sveglio durante la sessione,
  statistiche con contorno giallo/rosso e "Resync per minuto", puntatore a freccia (ADR 0042, 0043; da provare
  nell'app compilata)
- Risoluzione ridotta sotto 0,8/0,45 Mbit/s (75/50 %), viewer che riempie la finestra, statistiche fisse; changelog nell'app (ADR 0041)
- Worker Cloudflare con i limiti della revisione di sicurezza in produzione (verificato con due peer)
- Codice aperto (MIT): repository pubblico unico `KronosHub/Kronos-Remote-Support` con sorgente, CI e release; l'updater
  della 1.2.1 cerca prima lì e poi nel vecchio repository delle release (ADR 0040)
- Revisione di sicurezza e correzioni (ADR 0039): servizio Windows su copia protetta, password temporanea cambiata dopo 3 errori, limiti su rete locale/chat/Worker, appunti, pipeline fissate
- Barra laterale nella finestra principale: Supporto remoto, Dispositivi, Chat, Attività, Aggiornamenti (ADR 0038; da provare nell'app compilata)
- Signaling su Cloudflare Workers (gratuito), password con almeno 5 cifre e rinnovata a fine connessione (ADR 0035)
- Rete locale: scoperta mDNS + signaling diretto, collegamento senza server sulla stessa rete (ADR 0034)
- Agente Windows: controllo di finestre di amministratore (UAC) e schermata di blocco via servizio SYSTEM (ADR 0033); app installata verificata in VM
- Finestra separata per ogni sessione, appunti condivisi testo+file, più viewer sullo stesso host (ADR 0032)
- Kronos Quick Support: build `quick-access`, .exe / .zip / AppImage nelle release (ADR 0031)
- Barra viewer con traffico della sessione e CPU/RAM dell'app locale e del partner (ADR 0030)
- Vista "Tutti gli schermi": monitor composti in un'unica immagine lato host (ADR 0029)
- Qualità adattiva: bitrate/fps regolati dai report del viewer; fix buffer di riordino con perdite costanti (ADR 0028)
- Sessioni indipendenti dal signaling + keepalive WebSocket (v0.7.7)
- Requisiti e decisioni: ADR 0001–0009 in `docs/adr/`
- Toolchain: Rust 1.99 installato via rustup; ffmpeg/ffplay presenti (Homebrew)
- Workspace Cargo + git inizializzato (nessun commit ancora)
- `crates/capture`: trait `Capturer`, backend macOS ScreenCaptureKit, frame BGRA compatti
- `crates/codec`: `H264Encoder` (OpenH264), da BGRA ad Annex B
- `tools/capture-poc`: CLI che cattura, codifica, scrive `.h264` e stampa statistiche
- Test unitari: 54 ok (`cargo test --workspace`); clippy pulito
- Fase 2: signaling server (`apps/signaling`), `transport`, `peer-poc`; e2e locale ok (`scripts/e2e-local.sh`, RTT ~1 ms)
- App desktop `apps/desktop` (Tauri 2 + SvelteKit): ID, password, connessione, popup di conferma, test latenza, tray. DMG macOS in `target/release/bundle/dmg/`, installata in `/Applications`
- Repository GitHub privato iniziale; CI verde; installer v0.1.0 (pre-streaming) in release bozza
- Fase 3: streaming H.264 su traccia WebRTC + decodifica WebCodecs (ADR 0015), crate `protocol` e `stream`, fix VPN/ICE (ADR 0016), server non più configurabile (ADR 0017)
- Release bozza su GitHub: v0.1.0, v0.2.0 (streaming), v0.3.0 (controllo remoto + cattura Windows/Linux), v0.4.0 (multi-monitor)
- TURN coturn sulla VM, credenziali per sessione (ADR 0024; dalla v0.12.0 TURN opzionale consegnato dal Worker, ADR 0035); tipo di connessione nell'app; nome Kronos Remote Support (ADR 0025)
- Build/test con GitHub Actions ad avvio manuale (ADR 0026; ora tutto in `KronosHub/Kronos-Remote-Support`, ADR 0040)
- Aggiornamenti dall'app (updater Tauri firmato), release pubbliche su GitHub (ADR 0023; ora `KronosHub/Kronos-Remote-Support`)
- Streaming più robusto: buffer di riordino, keyframe limitati, niente frame skipping (ADR 0022)
- Accesso non presidiato con password personale, I miei dispositivi, avvio all'accesso (ADR 0021)
- Fase 4: crate `input` (mouse/tastiera, tasti fisici), cattura Windows DXGI e Linux X11, UI viewer con controllo (ADR 0018, 0019)
- Autenticazione: password + SPAKE2 + conferma host (ADR 0012), verificata end-to-end
- Server su VM: signaling + Caddy, systemd, certificato Let's Encrypt su `<ip-con-trattini>.sslip.io` (ADR 0011); dalla v0.12.0
  sostituito dal Worker Cloudflare `wss://kronos-signaling.kronos-signaling.workers.dev/ws` (ADR 0035)
- Test reali macOS: 1080p@30 ok (~17 ms/frame); Retina 3340x2160 solo ~11 fps (dettagli in DIARIO.md)

## Prossimo passo
- **2.4.2**: provare `connect` su Windows (cmd, PowerShell, password nascosta).
- **ADR 0079**: `checks.yml` (codice Windows), poi provare sul Mac mini l'interruttore "Schermo virtuale sempre
  attivo", il riavvio, il cambio di risoluzione durante una connessione e la release.
- **2.4.0**: provare `kronos-remote` su Windows (cmd e PowerShell, conferme, `m` con il monitor virtuale) e
  l'installazione del comando dalle Preferenze su Mac e Windows. VM lasciata alla schermata di accesso con
  "Avvia all'accesso" acceso per la prova: poi riavviarla (accesso automatico) e togliere la voce `Run` aggiunta.
- **2.3.1**: controllare il menu ridotto sul computer dello screenshot (circa 6 voci).
- **2.3.0 pubblicata**: provare con un monitor 4K/5K vero (Mac e Windows): scelta di una risoluzione,
  HiDPI, Ripristina dal computer controllato, Disconnetti e chiusura della finestra (risoluzione tornata prima
  della fine), rete staccata, app chiusa di forza su Windows (ripristino al riavvio).
- **2.2.2**: l'utente la prova subito dopo la pubblicazione.
- **2.2.1 pubblicata (2026-11-12)**: provare nell'app installata la barra che si ritira nel pallino, il pannello,
  "Ripristina barra", la puntina, la chat (linguetta trascinabile, messaggi a chat nascosta, chat fissata con lo
  schermo ridotto e il mouse preciso), tema chiaro, appunti accesi alla connessione.
- **2.2.0 pubblicata (2026-11-11)**: provare la risoluzione fissa dello schermo virtuale sul Mac mini, tema e nuove
  Preferenze nell'app installata.
- **2.1.2**: verificare che un'app Intel su un Mac Apple Silicon passi da sola alla versione nativa.
- **Remote `origin`** locale punta ancora a `albarth84/Remote-Desktop` (non esiste più): si pusha su `public`.
- **2.1.0 pubblicata (2026-11-03)**: `security-2.1` unito in `main`. Da riprovare sulla VM con l'aggiornamento
  vero: logout/riavvio/spegnimento con un partner collegato (avviso subito e ricollegamento), "Avvia all'accesso"
  spento (l'app la avvia il servizio).
- **Dividere i file grandi** (`+page.svelte` per finestra, `service.rs` per argomento) in una versione tranquilla.
- **Misurare la 2.0** con gli scenari di ADR 0062 (riposo, viewer, host Mac e Windows) e confrontare.
- **Provare la 1.9.4**: "solo da remoto" sulla VM Windows e su un Mac, voce Risoluzione adattata, ridimensionare
  la finestra, HD spento, fine sessione (risoluzione ripristinata).
- **Provare la 1.9.3**: Adatta / Intero / Pixel reali su Mac Retina e su Windows con scala 125–150 %; mouse preciso
  in tutte le modalità, scorrimento in Pixel reali.
- **Account GitHub**: push, workflow e release con l'account `KronosHub` (`gh auth switch -u KronosHub`);
  `albarth84` non ha più scrittura sul repository (403, 2026-10-21).
- **Provare la 1.9.1 sulla VM Windows dell'utente** (solo RDP): Aggiorna del servizio, opzione "solo da remoto",
  riavvio senza accesso, accesso RDP, chiusura di RDP senza uscire; GPU/CPU nella barra.
- **Provare la 1.7.0 su Windows**: monitor virtuale dall'app (UAC, conferma del driver, schermo 1920×1080 visto
  da remoto, Rimuovi) e `KronosVirtualMonitor.exe` da solo; mai provato su un PC vero.
- **Provare la 1.6.0**: Mac senza monitor (schermo virtuale, mouse e tastiera), PC Windows senza monitor
  (messaggio, chat, monitor collegato durante la sessione). Su Windows lo schermo virtuale richiederebbe un
  driver firmato (dopo SignPath) o un dummy plug HDMI.
- **Provare la 1.5.3** (entrambi i computer): sessioni lunghe senza cadute; se una cade, mandare il log di
  tutti e due i computer.
- **Provare la 1.4.0**: nome su entrambi i lati, blocco input (Mac e Windows, uscita con Esc ×3), pallino.
- **Provare la 1.3.0**: audio da Mac e da Windows (qualità, ritardo, sincronia con il video), pulsante HD; entrambi i
  computer vanno aggiornati (le versioni precedenti non aprono il canale audio).
- **Invio sulla schermata di accesso del Mac** (risolto, 2026-10-15): l'utente conferma che ora l'accesso da remoto
  funziona; probabilmente sistemato insieme alla sincronizzazione dei modificatori della 1.2.5.
- **Provare la 1.2.3 su Mac**: collegarsi a un Mac sulla finestra di accesso e sulla schermata di blocco, inserire la
  password (l'immagine deve riprendere in pochi secondi); tenere premuta una freccia nel Terminale; lasciare la
  sessione aperta oltre il tempo di stop del monitor. Poi le stesse prove su Windows.
- **Apertura del codice (in corso, ADR 0039)** — mancano: vedi "Da fare per l'open source" sotto.
0. Provare la 1.1.1 dall'aggiornamento: barra laterale; connessione in rete locale con conferma (prima risultava "rifiutata"); PC con VPN o macchine virtuali. Sui Mac controllare Privacy e sicurezza → Rete locale.
1. Verificare su host Windows (anche multi-monitor) e macOS reali le funzioni della 0.8.0: CPU/RAM/rete in alto; blocchi,
   risincronizzazioni, indicazione "qualità ridotta", voce "Tutti gli schermi". Se problemi: log (Windows `%LOCALAPPDATA%\tech.kronos.desktopremoto\logs`,
   Mac `~/Library/Logs/tech.kronos.desktopremoto`; righe `adaptive quality`).
2. Le molte risincronizzazioni viste su un Mac di prova possono dipendere dal bug del buffer di riordino corretto in 0.7.8: verificare.
3. Verificare Quick Support su Windows e Linux; incolla di file ricevuti in Finder/Explorer reali (0.9.0).
4. **Firma del codice** (rimandata, per ora nessun acquisto): Authenticode per Windows (WithSecure ha bloccato l'installer 0.8.0
   come sospetto) — Azure Trusted Signing o certificato OV/EV — e Apple Developer per macOS. Alternative gratuite:
   SignPath Foundation (progetti open source), Microsoft Store (MSIX firmato da Microsoft). Intanto: segnalazione falso positivo.
5. Migliorie: avvio cattura lento su monitor molto grandi; apertura più rapida in relay; dominio per nascondere l'IP;
   Apple Developer per eliminare l'avviso Gatekeeper.

## Da fare per l'open source (ADR 0039, 0040)
0. Archiviare il vecchio repository delle release quando non restano installazioni precedenti alla 1.2.1 (la 1.2.1 è
   pubblicata anche lì, solo `latest.json`).
1. SignPath Foundation: domanda inviata il 2026-10-20, in attesa di risposta. All'approvazione: app GitHub di
   SignPath sul repository, secret `SIGNPATH_API_TOKEN`, firma nel workflow (prima i programmi, poi gli installer);
   poi Microsoft Store con l'installer EXE firmato (account individuale gratuito, nome da prenotare). Segnalazione
   falso positivo a WithSecure ancora da fare.
2. Facoltativi: interruttore host per gli appunti (`allow_clipboard`), segreto personale cifrato con DPAPI su
   Windows, TURN di Cloudflare con credenziali temporanee, ID LAN mostrato come "non verificato", rimozione del
   servizio Windows alla disinstallazione.

## In coda (deciso con l'utente)
- **Microsoft Store** (gratuito): account Kronos su Partner Center (utente) + pagina informativa privacy; io: pacchetto
  MSIX in CI, avvio automatico via StartupTask, updater disattivato nella build Store. Distribuzione: link
  apps.microsoft.com / installer web firmato Microsoft / winget. I file GitHub restano non firmati (Quick Support escluso).

## Domande aperte
1. ~~VM Oracle~~ risolta: Oracle Linux 9.8 x86_64, 1 GB + 4 GB swap; non più usata dall'app dalla v0.12.0 (ADR 0035).
2. **Test Windows/Linux**: quali macchine sono disponibili per il porting della cattura?
3. ~~Repo GitHub~~ risolta: `KronosHub/Kronos-Remote-Support`, pubblico (ADR 0040).
