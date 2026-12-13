# Imperial Struggle — Rules & State Specification

> **Purpose:** This document is the single source of truth for Antigravity when building and testing the headless Rust rules engine (`rust_core/`). Fill in or verify any `[VERIFY]` items directly against the official GMT *Imperial Struggle* rulebook.

---

## 1. Game Overview & Win Conditions
* **Factions:** Britain (`Britain`) vs. France (`France`).
* **Structure:** 6 Turns across 3 Eras:
  * **Era 1 (Succession):** Turns 1 & 2, followed by the War of the Spanish Succession.
  * **Era 2 (Empire):** Turns 3 & 4, followed by the War of the Austrian Succession / Seven Years' War `[VERIFY exact war sequence per turn]`.
  * **Era 3 (Revolution):** Turns 5 & 6, followed by the American Revolutionary War.
* **Victory Point (VP) Track:**
  * Starts at **15 VP** (neutral midpoint).
  * **0 VP** = Immediate French Sudden Death Victory.
  * **30 VP** = Immediate British Sudden Death Victory.
  * If neither reaches 0 or 30 by the end of Turn 6 (after final War & Scoring): **< 15 VP** = France wins; **> 15 VP** = Britain wins; **15 VP** = `[VERIFY tie-breaker rule]`.

---

## 2. Core Board Entities & Tracks
* **Map Regions (4):** Europe, North America, Caribbean, India.
* **Space Types:**
  * **Political Spaces (Alliances / Capitals):** Flagged using **Diplomacy AP**; determine Region Prestige & Political Control.
  * **Economic Spaces (Markets):** Flagged using **Economic AP**; connected to Global Demand commodities (Cotton, Fur, Spice, Sugar, Tobacco) and Naval/Trade boxes.
  * **Naval Spaces & Squadrons:** Flagged/deployed using **Military AP**; control sea lanes and provide War theater bonuses.
  * **Forts:** Built on designated fort spaces using **Military AP**; protect adjacent spaces and add War theater strength.
* **Faction Tracks & Pools:**
  * **Victory Points (VP):** `0..=30` (start `15`).
  * **Treaty Points (TP):** Accumulated per faction; spent to play Event cards for their faction event or trigger special actions.
  * **Debt Limit & Current Debt:** Each faction has a current Debt level and a Debt Limit (`[VERIFY starting values per faction]`). Exceeding the Debt Limit incurs VP penalties and restricts spending.
  * **Available Flags / Forts / Squadrons:** Finite counter pools (`[VERIFY exact component limits]`).

---

## 3. Turn Sequence (Peace Turns 1–6)
Each Peace Turn executes the following phases in strict order:

1. **Setup / Turn Start Phase:**
   * Advance Turn marker; if entering a new Era, shuffle the new Era's Event Cards into the Event Deck `[VERIFY whether previous Era deck is reshuffled or replaced]` and update available Ministry Cards / Investment Tiles.
   * Reveal **Global Demand** tiles for the turn (awarding bonus VP/TP to the faction controlling the most un-exhausted Markets of each demanded resource).
   * Deal Event Cards up to hand limit (`[VERIFY hand size, e.g., 4 cards]`).
   * Place the **Investment Tile** pool face-up (`[VERIFY tile count per turn, e.g., 7 tiles]`).
2. **Ministry Selection Phase:**
   * Each player secretly selects **2 Ministry Cards** from their Era pool and reveals them simultaneously.
   * Exhausted Ministry cards from the prior turn are refreshed/discarded per Era rules `[VERIFY exact Ministry refresh rule]`.
3. **Action Rounds (4 Rounds per Player = 8 Alternating Turns):**
   * Determine Initiative (faction with lower VP or `[VERIFY initiative rule]` chooses who goes first).
   * On each Action Round, the active player:
     1. **Drafts 1 Investment Tile** from the remaining face-up pool.
     2. **Optionally Plays 1 Event Card** from hand (either for its printed Event effect—paying TP if required—or discarding for `[VERIFY base bonus if applicable]`).
     3. **Spends Action Points (AP)** printed on the drafted Investment Tile (`Diplomacy`, `Military`, `Economic`) plus any bonus AP from Ministry Cards or Events:
        * Shift/Flag Political spaces (Diplomacy AP; extra cost if protected by opponent Fort or adjacent control).
        * Shift/Flag Markets (Economic AP; extra cost if protected).
        * Build/Repair Forts, deploy/redeploy Naval Squadrons, or shift Conflict markers (Military AP).
        * Reduce Debt (`[VERIFY AP-to-Debt conversion rate]`).
4. **End-of-Turn Scoring & Housekeeping Phase:**
   * Score **Region Awards** (Prestige & Economic dominance in Europe, North America, Caribbean, India).
   * Score **Global Demand** (`[VERIFY if scored at start or end of turn]`).
   * Reset exhausted tiles/markers and check for Sudden Death VP (`0` or `30`).

---

## 4. War Turns (Resolved After Designated Turns)
When a War occurs (`[VERIFY exact War turns: after Turn 2, Turn 4, Turn 6]`):
1. **Reveal War Tiles / Bonus Cards:** Both players reveal hidden War tiles/cards assigned to each **War Theater** (e.g., Europe, North America, Caribbean, India, Naval).
2. **Calculate Theater Strength:**
   * Sum basic War Tile strength + bonus modifiers from controlled spaces, Forts, and Naval Squadrons in that theater.
3. **Resolve Each Theater:**
   * Compare Britain vs. France total strength in each theater.
   * Winner claims the **Theater Spoils** (VP swing, Treaty Points, and/or free space flips/flag shifts).
   * Ties are resolved by `[VERIFY War tie-breaker rule]`.
4. **War Cleanup:** Remove used War tiles/cards from play per Era rules.

---

## 5. Card Tracking & Hidden Information States (For Rust AI)
To power the card-aware IS-MCTS AI (`rust_core/src/ai/tracker.rs`), every card in `cards.json` must exist in one of five mutually exclusive zones:
* `InDrawDeck`: Face-down cards remaining in the current Era draw pile.
* `InBritainHand`: Known to Britain (and determinized/sampled when AI plays as France).
* `InFranceHand`: Known to France (and determinized/sampled when AI plays as Britain).
* `InDiscardPile`: Played cards eligible for reshuffle (visible to both players).
* `RemovedFromGame`: One-time Event cards marked `remove_after_play: true` (visible to both players, permanently out of pool).

---

## 6. Edge Cases & Rulebook Verification Checklist
Use this checklist with Antigravity to confirm exact numbers from your physical rulebook or Vassal module before finalizing Milestone 2:
* [ ] **Space Shifting Costs:** Exact AP cost to place a flag on an unflagged space vs. removing an opponent's flag vs. flipping an isolated space.
* [ ] **Fort & Squadron Protection:** Exact AP penalty (`+1` or `+2`) when targeting a space protected by an enemy Fort or Squadron.
* [ ] **Exhausted vs. Unflagged Spaces:** Rules governing when a space becomes exhausted (flipped/damaged) vs. removed, and how repairs work.
* [ ] **Ministry Card Triggers:** Exact timing windows (`Once per turn`, `Once per Era`, `Action Round`) for all 18 Ministry cards.
* [ ] **Event Card Conditions:** Prerequisite checks (e.g., *"Requires Britain controls at least 2 Markets in India"*) encoded as structured predicates in `cards.json`.
