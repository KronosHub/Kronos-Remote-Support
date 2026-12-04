# 0081 — Requisiti minimi di sistema dichiarati

**Data:** 2026-12-04 · **Stato:** accettata

## Contesto
La cattura sul Mac usa ScreenCaptureKit con la feature `macos_14_0` (ADR 0009), quindi serve macOS 14. Il bundle
però non dichiarava un minimo: `Info.plist` riportava il predefinito di Tauri (`LSMinimumSystemVersion` 10.13) e
il binario `minos 11.0`. Su macOS 11–13 l'app si installava e partiva senza poter catturare lo schermo; sotto la 11
non partiva, senza spiegazioni.

## Decisione
- `bundle.macOS.minimumSystemVersion = "14.0"` in `tauri.conf.json` (vale anche per Kronos Quick Support, che ne
  eredita la configurazione): macOS rifiuta di aprire l'app sulle versioni più vecchie, con il suo messaggio.
- Requisiti scritti nel README: macOS 14+, Windows 10/11 x64 con WebView2 (ARM in emulazione), Linux con glibc 2.35
  e WebKitGTK 4.1 (build su `ubuntu-22.04`, ADR 0014), sessione Xorg per essere controllati.

## Conseguenze
- Un Mac con macOS 13 o precedente non può usare l'app nemmeno per controllare altri computer: accettato, il
  supporto di versioni vecchie con due percorsi di cattura non vale la complessità.
