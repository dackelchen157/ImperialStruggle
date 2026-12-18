# Imperial Struggle — Rules & State Specification (2nd Printing)

> **Purpose:** Single source of truth for the headless Rust rules engine (`rust_core/`) and WPF UI (`frontend_wpf/`), verified against the GMT *Imperial Struggle* **2nd Printing** rulebook & Sequence of Play.

---

## 1. Game Overview & Win Conditions
* **Factions:** Britain (`Britain`) vs. France (`France`).
* **Structure:** 6 Peace Turns across 3 Eras interspersed with 4 War Turns:
  * **Era 1 (Succession):** Turn 1 → **War of the Spanish Succession (WSS)** → Turn 2.
  * **Era 2 (Empire):** Turn 3 → **War of the Austrian Succession (WAS)** → Turn 4 → **Seven Years' War (7YW)**.
  * **Era 3 (Revolution):** Turn 5 → **American War of Independence (AWI)** → Turn 6.
* **Victory Point (VP) Track (`rust_core` polarity):**
  * Starts at **15 VP** (neutral midpoint).
  * **0 VP** = Immediate French Sudden Death Victory.
  * **30 VP** = Immediate British Sudden Death Victory.
  * *(Note: On the physical GMT board track, 0 is Britain's end and 30 is France's end; `rust_core` encodes `0..=30` symmetrically with `30 = Britain` and `0 = France` so `+VP` always favors Britain.)*
* **Instant-Victory Checks (2nd Printing):**
  * **Peace Turn Step 13 (Victory Check Phase):**
    1. If either player reached the sudden-death VP threshold (**0 VP** for France or **30 VP** for Britain), that player wins immediately.
    2. **Peace Sweep Victory:** If one player won **all 4 Regional Awards AND all 3 Global Demand** commodities during Step 12 Scoring, that player wins an instant victory immediately.
  * **War Turn Step 2 (Victory Check Phase):**
    1. Immediately after Step 1 War Resolution resolves all theaters, check whether either player reached the sudden-death VP threshold (**0 VP** for France or **30 VP** for Britain) for an immediate victory before War cleanup / next turn setup.
  * **End of Turn 6 (Final Scoring):** If neither player achieved an instant victory by the end of Turn 6, **> 15 VP** = Britain wins, **< 15 VP** = France wins; exact tie at **15 VP** goes to the faction with **lower Debt** (Britain wins an exact Debt tie).

---

## 2. Core Board Entities & Tracks
* **Map Regions (4):** Europe, North America, Caribbean, India.
* **Space Types:**
  * **Political Spaces (Alliances / Capitals / Prestige):** Flagged using **Diplomacy AP**; determine Region Awards & Prestige control.
  * **Economic Spaces (Markets):** Flagged using **Economic AP**; supply Global Demand commodities (Cotton, Furs, Fish, Spice, Sugar, Tobacco).
  * **Naval Spaces & Squadrons:** Deployed from the Navy Box for **1 Military AP**; construct new Squadrons for **4 Military AP** (**2 Military AP** with qualifying Ministries / Slaving Contracts).
  * **Forts & Territories:** Built/repaired using **Military AP**; undamaged Forts and deployed Squadrons add `+1 AP` protection cost to adjacent/dashed-linked spaces and contribute War Theater strength.
* **Starting Tracks & Pools (Turn 1 Setup):**
  * **VP:** `15`, **Initiative:** France.
  * **Debt / Debt Limit:** `0 / 6` for both Britain and France. Exceeding Debt Limit awards `+1 VP` per excess Debt to the opponent (unless prevented by M-19 James Watt).
  * **Squadrons:** Britain starts with `2` in Navy Box (`4` unbuilt, max `6`); France starts with `1` in Navy Box (`6` unbuilt, max `7`).
  * **Starting Advantage Tiles:** Britain starts with **Wheat** face-up and ready on its player mat; France starts with **Algonquin Raids** face-up and ready on its player mat. All other 20 Advantages begin face-down on their board pentagons.
  * **Advantage Tile Lifecycle:**
    * Unowned on board pentagon: `is_face_up = false`.
    * Claimed onto a player mat: `is_face_up = true`, `acquired_this_turn = true` (*"Cannot be used during the turn it was acquired"*).
    * Activated during an Action Round: `is_exhausted = true` (persists until the Reset Phase even if lost/returned to its board pentagon mid-turn).

---

## 3. Peace Turn Sequence of Play (2nd Printing — Turns 1–6)
Each Peace Turn executes in strict 2nd Printing order:

1. **Step 1–5 — Era Deck, Debt Limit, Awards & Global Demand Setup:**
   * Advance Turn marker; when entering a new Era (Turns 3 & 5), shuffle that Era's Event Cards into the draw deck and refresh the Era Ministry pool.
   * Reveal **3 Global Demand** tiles for the turn (displayed at the 3 Global Demand board header slots).
   * Place **9 Investment Tiles** face-up in the Available Investment Tile pool (5 + 4 grid).
2. **Step 6b — Deal Event Cards Phase (2nd Printing 4.1.6):**
   * Deal **3 Event Cards** to each player (reshuffling the Discard Pile if the Draw Deck runs dry).
   * If a player holds **more than 3 Event Cards** in hand after dealing, they **discard down to 3 cards** (to the Discard Pile).
3. **Step 7 — Ministry Phase (2nd Printing 4.1.7):**
   * **Step 7a (First Peace Turn of an Era — Turns 1, 3, 5):** Both players secretly select **2** eligible Ministry Cards for the current Era and place them **face-down** (`is_revealed = false`) on their player mats.
   * **Step 7b (Second Peace Turn of an Era — Turns 2, 4, 6):** Players **retain** their active Ministries from the previous turn (any **face-up / revealed** Ministry card remains locked in play for the rest of the Era). Each player may **optionally exchange** any still **face-down** (`is_revealed = false`) Ministry card for another eligible unused Era Ministry card (placed face-down), or keep their current face-down cards.
   * Whenever a Ministry card's ability or keyword bonus is triggered during play, it automatically flips **face-up** (`is_revealed = true`).
4. **Step 8–9 — Action Phase (8 Alternating Action Rounds = 4 per Player):**
   * Turn 1 Initiative starts with **France**; on subsequent turns, Initiative goes to the player trailing in VP (alternating on exact 15 VP tie).
   * Each Action Round:
     1. **Draft 1 Investment Tile** from the remaining face-up pool (tracking per-faction draft order `1..=4`).
     2. **Optionally Play 1 Event Card** from hand (matching the tile's Major Action icon if the tile has the Event icon, or spending **1 TP** to play a non-matching Event Card), or Skip Event.
     3. **Spend Action Points (AP)** (`Diplomacy`, `Military`, `Economic`): Shift/Flag spaces, Build/Repair Forts, Deploy/Construct Squadrons, Remove Conflict markers, Buy Bonus War Tiles, Reduce Debt (`2 AP -> -1 Debt`), Take Debt for AP (`+1 Debt -> +1 AP`, max 2 per AR within Debt Limit), or Activate 1 ready Advantage Tile per AR.
5. **Step 10 — Reduce Treaty Points Phase (2nd Printing 4.1.10):**
   * **Before Scoring**, each player **forfeits all Treaty Points in excess of 4** (capping carried-over TP at `4`).
6. **Step 11–12 — Remaining Powers & Scoring Phase:**
   * Score all **4 Region Awards** (Europe, North America, Caribbean, India) for the faction controlling the most flags in each region.
   * Score all **3 Global Demand** commodities for the faction controlling the most Markets of each commodity (awarding Era-scaled VP, TP, and Debt reduction; TP earned during Scoring is kept).
   * Resolve end-of-turn Ministry scoring passives (e.g., M-2 John Law, M-7 East India Company).
7. **Step 13 — Victory Check Phase (2nd Printing 4.1.13):**
   * Check for immediate **VP sudden-death victory** (`0 VP` France / `30 VP` Britain).
   * Check for immediate **Peace Sweep instant victory** (one faction won **all 4 Regional Awards AND all 3 Global Demand** commodities this turn).
8. **Step 14 — Reset Phase:**
   * Refresh all Advantage Tiles (`is_exhausted = false`, `acquired_this_turn = false`) and reset once-per-turn Ministry usage flags.
   * Proceed to the scheduled **War Turn** (after Turns 1, 3, 4, 5), next **Peace Turn** (after Turn 2), or **Final Victory Check** (after Turn 6).

---

## 4. War Turn Sequence of Play (2nd Printing — After Turns 1, 3, 4, 5)
1. **Step 1 — War Resolution Phase (Exact 2nd Printing War Display Sheets):**
   * Reveal each faction's allocated Basic War Tile (1 per active conflict) and Bonus War Tiles (max 3 tiles per player per conflict; France starts WSS Pos 1 with 1 Bonus tile per the Living Playbook).
   * **Exact Bonus Strength per Conflict:**
     * Listed Political/Alliance spaces: **`+1`** per controlled space.
     * Listed Undamaged Forts: **`+1`** (Damaged Forts = **`0`**).
     * Listed Naval spaces: **`+1`** per deployed Squadron (including `7YW1` *Atlantic Dominance* across Europe, North America, and Caribbean).
     * Listed Conflict Markers: **`+1`** per Conflict marker on an opponent-controlled space in the conflict's region(s).
     * Listed Ministry Keywords: **`+1`** per active Ministry with `Governance` (`WSS2`) or `Style` (`WSS4`/`WAS4`), revealing that Ministry.
     * **Atlantic Dominance (`7YW1` → `7YW3`):** Winning `7YW1` by margin `2+` adds **`+2`** Bonus Strength in `7YW3` (*French & Indian War*).
   * **War Tile Bonus Effects:** `OpponentDebt1` (+1 Debt), `DamageFortOrReturnSquadron`, and `OpponentUnflagSpace` are strictly scoped to the active regional conflict's region(s).
   * **Per-Theater Margin-Tiered Winner & Loser Spoils:** Award exact printed VP, CP (Territory Conquests across the conflict's Region + listed Additional Territories), Market/Political unflags, Squadron removals (`7YW1` to Unbuilt; `AWI3` permanently removed from game), Jacobite Victory/Defeat markers (`WSS4`/`WAS4`), AWI USA/Canada Independence (`AWI1`), and **Loser TRP** catch-up points.
   * **WAS Carryover Special:** Each Bonus War Tile a player had in WAS (up to 3) grants a free Bonus War Tile in SYW.
2. **Step 2 — Victory Check Phase (2nd Printing 4.2.2):**
   * Immediately check for **instant VP sudden-death victory** (`0 VP` France / `30 VP` Britain) after resolving War theaters before performing War cleanup or advancing turns.
3. **Step 3–4 — War Cleanup & Advance Turn:**
   * Quell Conflict markers in resolved War regions, clear Byng marker and War Tile allocations, advance Turn counter, and deal initial War Tiles for the next upcoming War (or Final Victory Check if Turn 6 completed).

---

## 5. Card & Ministry Tracking (Zero-Leakage IS-MCTS AI)
To power the card-aware IS-MCTS AI (`rust_core/src/ai/tracker.rs`), every Event Card in `cards.json` exists in one of six mutually exclusive zones (`FutureEraPool`, `InDrawDeck`, `InBritainHand`, `InFranceHand`, `InDiscardPile`, `RemovedFromGame`), and opponent Ministry slots with `is_revealed == false` remain hidden and are freshly sampled from plausible Era-available opponent Ministries on every MCTS determinization.
