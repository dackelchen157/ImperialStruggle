"""
Imperial Struggle Vassal Asset Mapper & Copier
==============================================
Inspects vassal_extracted/buildFile.xml and vassal_extracted/images/ to:
  1. Copy matched artwork into:
       - frontend_xaml/Assets/Cards/     (41 Event Cards, 26 Ministry Cards, Card Back)
       - frontend_xaml/Assets/Tiles/     (24 Investment Tiles, 6 Global Demand Tiles + Back, War Tiles)
       - frontend_xaml/Assets/Counters/  (Flags, Forts, Squadrons, Conflict, Exhausted, 22x2 Advantages, Track markers)
  2. Enrich data/cards.json, data/tiles.json, and data/spaces.json with relative
     "image_file" fields pointing into Assets/...

Note: frontend_xaml/Assets/ is listed in .gitignore for copyright safety.

Usage:
    python tools/map_vassal_assets.py
"""

import argparse
import json
import os
import re
import shutil
import xml.etree.ElementTree as ET
from typing import Dict, Tuple


def slugify(name: str) -> str:
    s = re.sub(r"[^A-Za-z0-9]+", "_", name.strip()).strip("_")
    return s


def copy_asset(src_dir: str, src_name: str, assets_root: str, rel_dst: str) -> str:
    src_path = os.path.join(src_dir, src_name)
    if not os.path.isfile(src_path):
        raise FileNotFoundError(f"Missing Vassal source image: {src_path}")
    dst_path = os.path.join(assets_root, rel_dst.replace("/", os.sep))
    os.makedirs(os.path.dirname(dst_path), exist_ok=True)
    shutil.copy2(src_path, dst_path)
    return f"Assets/{rel_dst}".replace("\\", "/")


def main() -> None:
    parser = argparse.ArgumentParser(description="Map & copy Vassal images into frontend_xaml/Assets/ and update JSONs.")
    parser.add_argument("--repo-root", default=r"D:\Github\ImperialStruggle", help="Repository root directory")
    args = parser.parse_args()

    repo = args.repo_root
    img_dir = os.path.join(repo, "vassal_extracted", "images")
    build_file = os.path.join(repo, "vassal_extracted", "buildFile.xml")
    data_dir = os.path.join(repo, "data")
    assets_root = os.path.join(repo, "frontend_xaml", "Assets")

    # Parse buildFile.xml to verify Advantage tile front/back mappings directly from XML
    tree = ET.parse(build_file)
    root = tree.getroot()
    adv_xml_images: Dict[str, Tuple[str, str]] = {}
    for p in root.iter("VASSAL.build.widget.PieceSlot"):
        txt = p.text or ""
        en = p.attrib.get("entryName", "").strip()
        m = re.search(r"(AdvTile_[^,;]+\.(?:jpg|png)),(AdvTile_[^,;]+\.(?:jpg|png))", txt)
        if m and en:
            adv_xml_images[en] = (m.group(1), m.group(2))

    # Fallback mapping for exact Advantage names vs Vassal AdvTile filenames
    adv_explicit: Dict[str, Tuple[str, str]] = {
        "Algonquin Raids": ("AdvTile_Algonquin Raids.jpg", "AdvTile_Algonquin Raidsb.jpg"),
        "Fur Trade": ("AdvTile_Fur Trade.jpg", "AdvTile_Fur Tradeb.jpg"),
        "Iroquois Raids": ("AdvTile_Iroquois Raids.jpg", "AdvTile_Iroquois Raidsb.jpg"),
        "Wheat": ("AdvTile_Wheat.jpg", "AdvTile_Wheatb.jpg"),
        "Patriot Agitation": ("AdvTile_Patriot Agitation.jpg", "AdvTile_Patriot Agitationb.jpg"),
        "Fruit": ("AdvTile_Fruit.jpg", "AdvTile_Fruitb.jpg"),
        "Slaving Contracts": ("AdvTile_Slaving Contracts.jpg", "AdvTile_Slaving Contractsb.jpg"),
        "Rum": ("AdvTile_Rum.jpg", "AdvTile_Rumb.jpg"),
        "Pirate Havens": ("AdvTile_Pirate.jpg", "AdvTile_Pirateb.jpg"),
        "Letters of Marque": ("AdvTile_Letters of Marque.jpg", "AdvTile_Letters of Marqueb.jpg"),
        "Raids & Incursions": ("AdvTile_Raids Incursions.jpg", "AdvTile_Raids Incursionsb.jpg"),
        "Silk": ("AdvTile_Silk.jpg", "AdvTile_Silkb.jpg"),
        "Textiles": ("AdvTile_Textiles.jpg", "AdvTile_Textilesb.jpg"),
        "Power Struggle": ("AdvTile_Power Struggle.jpg", "AdvTile_Power Struggleb.jpg"),
        "Separatist Wars": ("AdvTile_Separatist Wars.jpg", "AdvTile_Separatist Warsb.jpg"),
        "Baltic Trade": ("AdvTile_Baltic Trade.jpg", "AdvTile_Baltic Tradeb.jpg"),
        "German Diplomacy": ("AdvTile_German Diplomacy.jpg", "AdvTile_German Diplomacyb.jpg"),
        "Central Europe Conflict": ("AdvTile_Central Europe Conflict.jpg", "AdvTile_Central Europe Conflictb.jpg"),
        "Silesia Negotiations": ("AdvTile_Silesia Negotiations.jpg", "AdvTile_Silesia Negotiationsb.jpg"),
        "Italy Influence": ("AdvTile_Italy Influence.jpg", "AdvTile_Italy Influenceb.jpg"),
        "Mediterranean Intrigue": ("AdvTile_Mediterranean Intrigue.jpg", "AdvTile_Mediterranean Intrigueb.jpg"),
        "Naval Bastion": ("AdvTile_Naval Bastion.jpg", "AdvTile_Naval Bastionb.jpg"),
    }

    copied_count = 0

    # ------------------------------------------------------------------
    # 1. Cards (41 Event Cards + 26 Ministry Cards + Card Back)
    # ------------------------------------------------------------------
    cards_path = os.path.join(data_dir, "cards.json")
    with open(cards_path, encoding="utf-8") as f:
        cards_data = json.load(f)

    card_back_rel = copy_asset(img_dir, "Card-Action Card Back.png", assets_root, "Cards/Card_Back.png")
    cards_data["card_back_image"] = card_back_rel
    copied_count += 1

    for ev in cards_data["event_cards"]:
        src_img = ev["image"]
        ext = os.path.splitext(src_img)[1].lower()
        rel = copy_asset(img_dir, src_img, assets_root, f"Cards/{ev['id']}{ext}")
        ev["image_file"] = rel
        copied_count += 1

    for mn in cards_data["ministry_cards"]:
        src_img = mn["image"]
        ext = os.path.splitext(src_img)[1].lower()
        rel = copy_asset(img_dir, src_img, assets_root, f"Cards/{mn['id']}{ext}")
        mn["image_file"] = rel
        copied_count += 1

    with open(cards_path, "w", encoding="utf-8") as f:
        json.dump(cards_data, f, indent=2, ensure_ascii=False)

    # ------------------------------------------------------------------
    # 2. Tiles (24 Investment Tiles + 6 Global Demand Tiles + War Tiles)
    # ------------------------------------------------------------------
    tiles_path = os.path.join(data_dir, "tiles.json")
    with open(tiles_path, encoding="utf-8") as f:
        tiles_data = json.load(f)

    for inv in tiles_data["investment_tiles"]:
        src_img = inv["image"]
        ext = os.path.splitext(src_img)[1].lower()
        rel = copy_asset(img_dir, src_img, assets_root, f"Tiles/{inv['id']}{ext}")
        inv["image_file"] = rel
        copied_count += 1

    # Global Demand Tiles (6 commodities + back)
    gd_sources = [
        ("Furs", "Global Demand_Furs.png", "Tiles/GD_Furs.png"),
        ("Spice", "Global Demand_Spice.png", "Tiles/GD_Spice.png"),
        ("Fish", "Global Demand_Fish.png", "Tiles/GD_Fish.png"),
        ("Tobacco", "Global Demand_tobacco.png", "Tiles/GD_Tobacco.png"),
        ("Sugar", "Global Demand_Sugar.png", "Tiles/GD_Sugar.png"),
        ("Cotton", "Global Demand_Cotton.png", "Tiles/GD_Cotton.png"),
    ]
    gd_back = copy_asset(img_dir, "Global Demand_Back.png", assets_root, "Tiles/GD_Back.png")
    copied_count += 1
    gd_list = []
    for comm, src_name, dst_rel in gd_sources:
        rel = copy_asset(img_dir, src_name, assets_root, dst_rel)
        copied_count += 1
        gd_list.append({
            "id": f"GD_{comm}",
            "commodity": comm,
            "image": src_name,
            "image_file": rel,
        })
    tiles_data["global_demand_back_image"] = gd_back
    tiles_data["global_demand_tiles"] = gd_list

    # Regional Award Tiles (8-tile Era pool from 5 distinct front designs + Award_Back.png)
    award_back = copy_asset(img_dir, "Award_Back.png", assets_root, "Counters/Award_Back.png")
    copied_count += 1
    award_specs = [
        ("AWARD_3", "3 VP Award", 3, 0, 2, 1, "Award_3.png", "+3 VP if leading this region by +2 or more flags."),
        ("AWARD_2", "2 VP Award", 2, 0, 2, 1, "Award_2.png", "+2 VP if leading this region by +2 or more flags."),
        ("AWARD_1", "1 VP Award", 1, 0, 1, 2, "Award_1(x2).png", "+1 VP for controlling a simple majority (+1 or more flags) in this region."),
        ("AWARD_1_TRP", "1 VP + 1 TP Award", 1, 1, 1, 2, "Award_1 TRP(x2).png", "+1 VP and +1 Treaty Point for controlling a simple majority (+1 or more flags) in this region."),
        ("AWARD_0_TRP", "1 TP Award", 0, 1, 1, 2, "Award_0 TRP(x2).png", "+1 Treaty Point (0 VP) for controlling a simple majority (+1 or more flags) in this region."),
    ]
    award_list = []
    for aid, name, vp, tp, min_margin, copies, src_name, rules_text in award_specs:
        rel = copy_asset(img_dir, src_name, assets_root, f"Counters/{src_name}")
        copied_count += 1
        award_list.append({
            "id": aid,
            "name": name,
            "vp": vp,
            "tp": tp,
            "min_margin": min_margin,
            "copies": copies,
            "image": src_name,
            "image_file": rel,
            "rules_text": rules_text,
        })
    tiles_data["award_back_image"] = award_back
    tiles_data["award_tiles"] = award_list

    # War Tiles (deduplicated file copies for shared Basic War Tile art)
    copied_war_map: Dict[str, str] = {}
    for wt in tiles_data["war_tiles"]:
        src_img = wt["image"]
        if src_img not in copied_war_map:
            ext = os.path.splitext(src_img)[1].lower()
            clean_name = f"War/{slugify(os.path.splitext(src_img)[0])}{ext}"
            rel = copy_asset(img_dir, src_img, assets_root, f"Tiles/{clean_name}")
            copied_war_map[src_img] = rel
            copied_count += 1
        wt["image_file"] = copied_war_map[src_img]

    with open(tiles_path, "w", encoding="utf-8") as f:
        json.dump(tiles_data, f, indent=2, ensure_ascii=False)

    # ------------------------------------------------------------------
    # 3. Counters & Spaces (Flags, Forts, Squadrons, Advantages, Awards)
    # ------------------------------------------------------------------
    spaces_path = os.path.join(data_dir, "spaces.json")
    with open(spaces_path, encoding="utf-8") as f:
        spaces_data = json.load(f)

    counter_specs = {
        "control_britain": ("Control_BR.png", "Counters/Control_Britain.png"),
        "control_france": ("Control_FR.png", "Counters/Control_France.png"),
        "control_spain": ("Control_SP.png", "Counters/Control_Spain.png"),
        "control_usa": ("Control_USA.png", "Counters/Control_USA.png"),
        "fort_damaged": ("Markers_FortDamaged.png", "Counters/Fort_Damaged.png"),
        "squadron_britain": ("Squadron-BR.png", "Counters/Squadron_Britain.png"),
        "squadron_france": ("Squadron-FR.png", "Counters/Squadron_France.png"),
        "conflict": ("Markers_Conflict.png", "Counters/Conflict.png"),
        "exhausted": ("Markers_Exhausted.png", "Counters/Exhausted.png"),
        "huguenot": ("Markers_NewWorldHuguenots.png", "Counters/Huguenot.png"),
        "vp": ("Markers_VictoryPoints.png", "Counters/Markers_VictoryPoints.png"),
        "game_turn": ("Markers_Game Turn.png", "Counters/GameTurn.png"),
        "initiative_britain": ("Markers_Initiative-BR.png", "Counters/Initiative_Britain.png"),
        "initiative_france": ("Markers_Initiative-FR.png", "Counters/Initiative_France.png"),
        "debt_britain": ("Markers_Current Debt-BR.png", "Counters/Debt_Britain.png"),
        "debt_france": ("Markers_Current Debt-FR.png", "Counters/Debt_France.png"),
        "debt_limit_britain": ("Markers_DebtLimit-BR.png", "Counters/DebtLimit_Britain.png"),
        "debt_limit_france": ("Markers_DebtLimit-FR.png", "Counters/DebtLimit_France.png"),
        "tp_britain": ("Markers_TreatyPoints-BR.png", "Counters/TP_Britain.png"),
        "tp_france": ("Markers_TreatyPoints-FR.png", "Counters/TP_France.png"),
        "award_back": ("Award_Back.png", "Counters/Award_Back.png"),
    }

    counter_images: Dict[str, str] = {}
    for key, (src_name, dst_rel) in counter_specs.items():
        counter_images[key] = copy_asset(img_dir, src_name, assets_root, dst_rel)
        copied_count += 1
    spaces_data["counter_images"] = counter_images

    # Map starting/default image_file onto each playable space
    align_to_counter = {
        "Britain": counter_images["control_britain"],
        "France": counter_images["control_france"],
        "Spain": counter_images["control_spain"],
    }
    for sp in spaces_data["spaces"]:
        sp["image_file"] = align_to_counter.get(sp.get("starting_alignment", "Neutral"))

    # Map all 22 Advantage Pentagons (active + exhausted) and 4 Region Award Boxes
    adv_mapped = 0
    for mv in spaces_data["missing_vassal_spaces"]:
        if mv["type"] == "Advantage_Pentagon":
            clean = mv["name"].replace(" (Advantage)", "").strip()
            front_src, back_src = adv_xml_images.get(clean) or adv_explicit[clean]
            slug = slugify(clean)
            mv["image_file"] = copy_asset(img_dir, front_src, assets_root, f"Counters/Adv_{slug}.jpg")
            face_up_rel = copy_asset(img_dir, back_src, assets_root, f"Counters/Adv_{slug}b.jpg")
            mv["face_up_image_file"] = face_up_rel
            mv["exhausted_image_file"] = face_up_rel
            copied_count += 2
            adv_mapped += 1
        elif mv["type"] == "Region_Award_Box":
            mv["image_file"] = counter_images["award_back"]
        elif mv["type"] == "Box" and mv["name"] == "Navy Box":
            mv["image_file"] = counter_images["squadron_britain"]

    with open(spaces_path, "w", encoding="utf-8") as f:
        json.dump(spaces_data, f, indent=2, ensure_ascii=False)

    # Calculate total size of Assets/{Cards,Tiles,Counters}
    total_bytes = 0
    file_total = 0
    for sub in ("Cards", "Tiles", "Counters"):
        sub_dir = os.path.join(assets_root, sub)
        for root_d, _, files in os.walk(sub_dir):
            for fn in files:
                file_total += 1
                total_bytes += os.path.getsize(os.path.join(root_d, fn))

    print("=== ASSET MAPPING COMPLETE ===")
    print(f"Event Cards mapped      : {len(cards_data['event_cards'])} (+ Card Back)")
    print(f"Ministry Cards mapped   : {len(cards_data['ministry_cards'])}")
    print(f"Investment Tiles mapped : {len(tiles_data['investment_tiles'])}")
    print(f"Global Demand mapped    : {len(gd_list)} (+ Back)")
    print(f"War Tiles mapped        : {len(tiles_data['war_tiles'])} ({len(copied_war_map)} unique images)")
    print(f"Advantages mapped       : {adv_mapped} (front + exhausted = {adv_mapped * 2} files)")
    print(f"Core Counters mapped    : {len(counter_images)}")
    print(f"Total files in Assets/{{Cards,Tiles,Counters}}: {file_total} ({total_bytes / (1024*1024):.2f} MB)")


if __name__ == "__main__":
    main()
