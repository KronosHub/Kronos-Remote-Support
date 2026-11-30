# 0080 — Collegarsi a un altro computer da terminale

**Data:** 2026-11-30 · **Stato:** accettata

## Contesto
`kronos-remote` (ADR 0078) mostrava solo ID e password di questo computer e rispondeva alle richieste in arrivo.
L'utente vuole anche aprire da terminale un collegamento verso una macchina remota.

## Decisione
- **`kronos-remote connect <ID o nome> [--personale]`** (anche `collega`): si aggancia all'app o la avvia nascosta
  **senza** `--cli-owned` (la finestra del viewer è dell'app, che deve restare aperta), manda la richiesta
  `Connect { target, password, personal }` e aspetta al massimo 90 s (`CONNECT_TIMEOUT`, conferma del partner
  compresa): `view_opened` → codice 0, `connect` con errore, `view_closed` o un log di livello `error` → codice 1.
  Se una sessione verso quel computer è già aperta, la sua finestra viene in primo piano (codice 0).
- **Password**: chiesta senza eco (`rpassword`); da una pipe si legge la prima riga di stdin (script). Mai negli
  argomenti, che altri utenti vedrebbero con `ps`. Temporanea di default, personale con `--personale`.
- **Dispositivi salvati**: per nome (maiuscole indifferenti) o ID, senza password (si usa il segreto salvato).
  L'app manda nel `hello` solo ID e nome dei dispositivi con segreto, mai i segreti.
- **In modalità testo**: `c <ID o nome> [p]` fa lo stesso; i messaggi `view_opened`/`view_closed` si vedono come
  righe ● / ○. Il ciclo di lettura non tiene bloccato stdin, così `c` può leggere la password da una pipe.
- Lato app: `start_connect`/`start_connect_device` in `lib.rs` (gli stessi controlli dei comandi della finestra),
  `Service::saved_devices`, eventi `ViewOpened`/`ViewClosed` inoltrati al terminale.

## Conseguenze
- Provato sul Mac con due copie di prova (`tech.kronos.krstesta`/`b`): collegamento con conferma, seconda
  richiesta con finestra già aperta, password errata, blocco dopo troppi tentativi, comando `c`.
- Quick Support rifiuta i collegamenti in uscita come dalla finestra.
