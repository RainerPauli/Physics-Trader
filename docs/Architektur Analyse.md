# Architektur-Analyse: Vom Propheten zum Physiker v4.0

## Executive Summary
Diese Analyse dokumentiert den Technologiewechsel von einer rein direktionalen Prädiktion ("Prophet") hin zu einer mikrostrukturbasierten Liquiditätsbereitstellung ("Physiker"). Das System nutzt nun eine **Mathematical Evolution Engine (MEE v3.0)**, um adaptive Maker-Strategien zu züchten und Marktumgebungen (Regime) physikalisch zu bewerten.

## 🏗️ Die Allianz-Hierarchie: Capture vs. Select

Um maximale Stabilität zu gewährleisten, trennt das System nun strikt zwischen der Datenerfassung (Raw-DNA) und der qualitätsgesicherten Auswahl (MEE-Elite):

### 1. Raw-DNA (Capture/Janitor)
- **Ziel**: Jedes Asset ab $50k Vol physisch dokumentieren.
- **Philosophie**: "Gefiltert wird später". Wir brauchen die Rohdaten, um marktübergreifende Korrelationen zu verstehen.

### 2. MEE-Quality-Gate (Select/Gatekeeper)
- **Ziel**: Identifikation der Crème de la Crème für die aktive MEE-Evolution.
- **Signifikanz-Fenster**: **5.000 Snapshots** (~15-30 Min. Daten) sind zwingend erforderlich, bevor eine Auswahl erfolgt.
- **Entscheidung**: Statt statischer Gaps entscheidet der **MEE-Score (>= 60.0)** über die Beförderung zur Elite.
- **Lifecycle**: Assets starten in der *Probation* und werden entweder zu *Elite* befördert oder bei mangelnder Qualität *exkommuniziert* (Bann).

---

## 🏗️ Kern-Komponenten & Neue Features

### 1. Researcher: MEE-Driven Selection
Der Researcher wurde von einer statischen Gatekeeper-Logik auf eine **evitierte Qualitätsbewertung** umgestellt.
- **Gated Persistence**: Nur verifizierte Elite-Assets landen dauerhaft in der `profiles`-Tabelle und im JSON-Export.
- **Memory-Management**: Banned Assets werden zur Laufzeit sofort aus dem Speicher entfernt.

### 2. MEE v3.0: Maker-PnL Fitness
Die Evolution erfolgt über eine realistische **Maker-PnL-Simulation**.
- **Post-Only Simulation**: Berücksichtigung von Maker-Rebates (0.3 bps) und simulierter Order-Rejection.
- **Fitness-Metrik**: Optimierung des Netto-PnL unter Einbeziehung von Inventory-Risiken.

### 3. Virtual Backtester: Regime-Adaptive Kontrolle
Der Backtester fungiert als finale Brücke zur Live-Ausführung.
- **Regime-Hebel (Leverage Modulation)**:
    - **Oscillatory**: 2.0x - 2.1x (Sicheres Reversion-Umfeld).
    - **Trend**: 5.0x (Aggressiver Impuls-Follow).
- **Force-Close Parity**: Zwangsliquidierung am Ende der Testperiode für ehrliche Performance.

---

## 📈 Strategie-Brücke (PDF-Integration)
- **OFI (Order Flow Imbalance)**: Integration in die `L2Dna`.
- **VPIN**: Nutzung als Inventory-Risiko-Indikator.
- **Ghost Liquidity**: Detektion von Scheinliquidität zur Korrektur der Fill-Wahrscheinlichkeit.

---

## 🏁 Fazit
Das System ist nun **statistisch robust**. Die 5.000-Snapshot-Schwelle eliminiert Zufallstreffer, und der MEE-Score stellt sicher, dass wir nur in Märkten handeln, deren physikalische Struktur mathematisch profitabel bespielbar ist.

> [!IMPORTANT]
> Die Allianz nutzt nun die MEE nicht mehr nur zum Strategie-Bau, sondern bereits als **Filterorgan** für die Marktauswahl.
