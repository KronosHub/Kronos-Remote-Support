# 0079 — Schermo virtuale sempre attivo sul Mac e risoluzione cambiata subito

**Data:** 2026-11-30 · **Stato:** accettata

## Contesto
Sul Mac senza monitor (Mac mini usato solo da remoto) la risoluzione fissa dello schermo virtuale (ADR 0065) valeva
dalla connessione successiva: chi la cambiava dalle Preferenze durante una sessione doveva disconnettersi e
ricollegarsi. Inoltre lo schermo virtuale (`CGVirtualDisplay`, ADR 0048/0064) esiste solo finché vive il processo
che l'ha creato: ad app chiusa il Mac resta senza schermo (o con lo schermo fittizio che si cattura male). L'utente
vuole il cambio immediato e uno schermo "installato nel sistema", attivo anche ad app chiusa.

Un vero driver video sul Mac sarebbe un'estensione DriverKit, che richiede un entitlement concesso da Apple: non
alla portata di un progetto gratuito. Su Windows il monitor virtuale è già un driver di sistema (ADR 0049) e resta
dopo la chiusura dell'app.

## Decisione
- **Cambio immediato**: `set_virtual_size` manda `HostCommand::VirtualSize` a ogni sessione ospitata. Se la sessione
  condivide lo schermo virtuale, con una misura fissa libera prima la risoluzione scelta da chi controlla, porta lo
  schermo alla misura (`set_virtual_size`, la stessa attesa di `ensure_screen`) e fa ripartire la cattura; con
  "Automatica" manda di nuovo `ResolutionAdjustable`. In entrambi i casi rimanda `DisplayModes` (menu Risoluzione
  vuoto con misura fissa, pieno con Automatica). Nessun messaggio nuovo nel protocollo.
- **Schermo sempre attivo** (Preferenze › Schermo, interruttore "Schermo virtuale sempre attivo", solo Mac senza
  schermo integrato e app completa): un LaunchAgent `~/Library/LaunchAgents/<identifier>.virtual-display.plist`
  avvia l'eseguibile dell'app con `--virtual-display <versione>` all'accesso dell'utente (`RunAtLoad`,
  `KeepAlive` se esce con errore, solo sessione `Aqua`). Il processo (`always_on::run`) non apre Tauri: crea lo
  schermo con numero di serie 2 (`create_always_on`, alla misura delle Preferenze), lo rende principale una volta se
  il computer è "usato solo da remoto" (`take_over`), rilegge le Preferenze ogni 0,4 s e cambia misura con
  `set_size` (`applySettings` con quella modalità per prima e `kCGConfigureForSession`). Esce da solo se il plist
  sparisce.
- **L'app usa quello schermo** invece di crearne uno: `virtual_display::shared` riconosce lo schermo con fornitore e
  prodotto 0x4b52 e serie 2 (`always_on`) e lo avvolge senza possederlo (`is_always_on`). Le sessioni lo adottano
  anche senza "solo da remoto" quando è lo schermo principale; `monitor_back` non lo lascia mai. Il cambio di misura
  di quello schermo lo fa il processo di sfondo: la sessione aspetta solo che macOS lo applichi.
- All'avvio l'app riscrive il plist se è cambiato eseguibile o versione e riavvia il processo (`always_on::refresh`):
  dopo un aggiornamento gira il codice nuovo.

## Conseguenze
- Provato su questo Mac (che ha uno schermo integrato, quindi solo con l'esempio `capture --example always_on`):
  schermo creato a 1600×900, ridimensionato a 2560×1440 al volo, visto da un altro processo, sparito con il
  processo. Una risoluzione cambiata da un altro processo e poi ripristinata (`resolution::restore`) torna alla
  misura dello schermo sempre attivo: non serve che il processo la ricontrolli.
- Da provare sul Mac mini: interruttore, riavvio, avviso di macOS "elemento in background aggiunto", cambio di misura
  durante una connessione, schermo usato dopo l'aggiornamento dell'app.
- Prima dell'accesso (schermata di login, FileVault) non c'è: il LaunchAgent parte con la sessione dell'utente.
- Togliere "solo da remoto" con lo schermo sempre attivo già principale lascia la disposizione fino al riavvio
  del processo (interruttore spento e riacceso, o logout).
- ADR 0065: "una risoluzione fissa vale dalla connessione successiva" non vale più.
