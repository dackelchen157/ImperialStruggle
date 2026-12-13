# Technical Architecture: Imperial Struggle (XAML + C# + Rust Core)

## 1. High-Level Stack & Division of Labor
This architecture separates visual presentation from game logic so each layer matches its owner's strengths:

* **Presentation Layer (`frontend_xaml/` - C# & XAML):**
  * **Views (`*.xaml`):** Owned by you (Graphic Artist / XAML Designer). Handles the zoomable map canvas, card templates, track markers, investment tile trays, and animations.
  * **ViewModels (`*ViewModel.cs`):** Owned by Antigravity. Implements MVVM (`INotifyPropertyChanged`, `RelayCommand`) to bridge XAML bindings to the Rust engine without freezing the UI thread.
* **Core Engine & AI (`rust_core/` - Rust DLL):**
  * Owned by Antigravity. Compiles to a native Windows library (`imperial_struggle_core.dll`).
  * Holds the entire `GameState`, enforces rules, tracks deck/discard/removed cards, and executes Information Set Monte Carlo Tree Search (IS-MCTS) across background threads.
* **Data Layer (`data/` - JSON & CSV):**
  * Parsed directly from the extracted Vassal module (`buildFile.xml`) and cross-checked against `Rules_Spec.md`.

---

## 2. Repository Folder Structure

```text
ImperialStruggle/
├── docs/
│   ├── Rules_Spec.md               # Single source of truth for game rules & edge cases
│   └── Architecture_XAML_Rust.md   # This technical blueprint
├── tools/
│   └── vassal_parser/              # One-off script to convert Vassal XML -> JSON/CSV
├── data/
│   ├── spaces.json                 # Map spaces, regions, adjacencies, pixel coords
│   ├── tiles.json                  # Investment tiles (APs, bonuses, major events)
│   └── cards.json                  # Event & Ministry cards (era, faction, effect IDs)
├── rust_core/                      # Cargo library project (cdylib)
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs                  # C-ABI FFI exports for C# interop
│       ├── state.rs                # Cloneable, lightweight GameState structs
│       ├── rules.rs                # Legal move generator & state transition logic
│       ├── ai/
│       │   ├── tracker.rs          # Card counting & hidden-hand determinization
│       │   ├── heuristic.rs        # Strategic objective & board evaluator
│       │   └── mcts.rs             # Parallel IS-MCTS search tree
│       └── tests/                  # Automated rule & AI-vs-AI simulation tests
└── frontend_xaml/                  # .NET 8/9 WPF (or Avalonia) C# Project
    ├── Views/                      # Your XAML layouts (BoardView.xaml, CardView.xaml)
    ├── ViewModels/                 # Antigravity's MVVM C# binding classes
    ├── Interop/                    # P/Invoke bridge calling imperial_struggle_core.dll
    └── Assets/                     # Custom vector/raster board & card art
```

---

## 3. How XAML Talks to Rust (The Clean Bridge)
To keep C# interop simple and bug-free, data crosses the boundary using **JSON strings** over a minimal C-ABI interface:

1. **Initialization:** C# calls `init_game(data_dir_path)` -> returns a handle/pointer to the Rust `GameState`.
2. **UI Refresh:** C# calls `get_ui_state_json(handle)` -> Rust returns a clean JSON snapshot of board ownership, tracks, visible hands, and legal actions. C# deserializes it into ObservableCollections for XAML.
3. **Player Action:** User clicks a space or card in XAML -> XAML triggers a bound `ICommand` -> C# calls `apply_action_json(handle, action_json)` -> Rust validates, updates state, and returns the updated state.
4. **AI Turn:** C# runs `compute_ai_move_json(handle, difficulty_ms)` on a background `Task.Run()` thread so XAML stays responsive -> Rust runs IS-MCTS and returns the chosen action.

---

## 4. Phased Build Roadmap

### Milestone 1: Data Extraction (Vassal -> JSON/CSV)
* **Goal:** Populate `data/spaces.json`, `data/tiles.json`, and `data/cards.json` automatically from the extracted Vassal `buildFile.xml`.
* **Verification:** Spot-check generated entries against the physical/PDF rulebook and verify board space coordinates.

### Milestone 2: Headless Rust Rules Engine
* **Goal:** Implement turn phases, action points, investment tiles, event/ministry cards, global demand, wars, and victory conditions in `rust_core/`.
* **Verification:** `cargo test` passes unit tests for every rule, plus 5,000 automated random-vs-random games complete with zero panics or illegal states.

### Milestone 3: Card-Aware IS-MCTS AI
* **Goal:** Build the card tracker (deck/discard/removed awareness), strategic objective evaluator, and multi-threaded IS-MCTS solver.
* **Verification:** Run terminal AI-vs-AI tournaments to confirm strategic play and tune difficulty time budgets (e.g., 500ms Easy, 2000ms Hard).

### Milestone 4: XAML Board & Custom Art Integration
* **Goal:** Build the interactive board, tracks, hand tray, and war resolution screens in XAML while Antigravity wires the C# ViewModels.
* **Verification:** Play full end-to-end matches against the Rust AI in the desktop app.
