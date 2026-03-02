# Allianz MEE v4.5.0: Deep Physics & Volumetric Integrity

Erfolgreiche Implementierung der Allianz-Strategie v4.5.0 "Ordinal Integrity". Das System wurde von L1 auf L20-Tiefe skaliert, um strukturellen Marktdruck (MLOFI-20) und flüchtige Liquidität (Ghost-20) präzise zu erfassen.

## Hauptänderungen

### 1. MLOFI-20 (Deep-Druck Sensor)
- **Registry & Logic**: In `registry.rs` wurde `mlofi_20` implementiert. 
- **Gewichtung**: Exponentielle Glättung ($w_i = e^{-0.15 \cdot (i-1)}$) priorisiert innere Level für den Impuls und äußere Level (bis L20) für den strukturellen Trend.
- **Mapping**: Das aggregierte Ergebnis wird direkt auf `Signal::ofi` gemappt.

### 2. Volumetrische Ghost-Detection (Deep-Ghost)
- **Registry**: `ghost_liquidity_ratio_20` überwacht Volumen-Schwund über 20 Level.
- **Validierung**: Abgezogenes Volumen wird gegen die `TradeDna` (Absorption) geprüft. Differenzen erhöhen den `Risk::ghost` Faktor.
- **Registry Gate**: Ein quadratischer Ghost-Malus im `coherence_gate` sorgt dafür, dass instabile Märkte (wie PUMP oder FARTCOIN) bei hohem Ghost-Rauschen sofort gesperrt werden.

### 3. Kybernetische Fitness & Simulation
- **mod_core.rs**: Die `MakerPnl` Funktion belohnt nun die Korrelation zwischen Signal-Richtung und MLOFI-20 Druck.
- **Slippage-Malus**: Der Backtester in `main.rs` simuliert ein "Wegrutschen" (Slippage) proportional zum Ghost-Faktor.
- **Post-Only Rejects**: Die Reject-Wahrscheinlichkeit im Simulationsterminal steigt dynamisch mit dem Ghost-Rauschen.

### 4. WebSocket Stabilität (Researcher Fix)
- **Abo-Throttling**: Einführung einer 30ms Pause pro Symbol-Abonnement. Dies verhindert, dass der Hyperliquid-Server die Verbindung wegen zu vieler Nachrichten in kurzer Zeit trennt (Spam-Schutz).
- **Reconnection Guard**: Eine obligatorische Verzögerung von 2 Sekunden vor jedem Verbindungsaufbau verhindert "Tight Loops" bei instabilen Leitungen.
- **Betroffene Sonden**: `ws_trades.rs`, `ws_l2book.rs`, `ws_asset_ctx.rs`.

## Verifizierte Ergebnisse

Das System wurde erfolgreich mit dem `allianz_research_v2.db` Datensatz kompiliert und gestartet.

- **Kompilierung**: OK (Release-Build mit Rayon-Parallelisierung).
- **PEP-Resonanz**: Verankert bei `0.7143`.
- **Evolutions-Beispiel (HYPE)**:
  - **Maker-PnL-Fit**: `0.009797`.
  - **Leverage**: `2.1x`.
  - **Registry Gate**: `0.5049` (Stabil).

---

> [!IMPORTANT]
> Die Strategie ist nun "physik-bewusst". Sie weicht Märkten mit hoher Ghost-Liquidity aktiv aus und nutzt den 20-Level-Druck als Bestätigung für Maker-Einträge.

render_diffs(file:///e:/Physics-trader/mee/src/main.rs)
render_diffs(file:///e:/Physics-trader/mee/src/mee/registry.rs)
render_diffs(file:///e:/Physics-trader/mee/src/mee/mod_core.rs)
