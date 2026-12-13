"""
Imperial Struggle Vassal XML -> JSON Data Extractor (Milestone 1)
=================================================================
Parses the extracted Vassal module (vassal_extracted/buildFile.xml) alongside
the OpenCV board coordinate map (data/board_spaces.json) and verified card/tile
rules metadata from the module assets to generate:
  1. data/spaces.json  - Enriched 172 spaces + missing Vassal spaces catalog
  2. data/tiles.json   - 24 Investment Tiles + 128 War Tiles (Basic & Bonus)
  3. data/cards.json   - 41 Event Cards + 26 Ministry Cards

Usage:
    python tools/vassal_parser/extract_vassal_data.py \
        --build-file vassal_extracted/buildFile.xml \
        --board-spaces data/board_spaces.json \
        --output-dir data
"""

import argparse
import json
import math
import os
import re
import xml.etree.ElementTree as ET
from typing import Any, Dict, List, Optional, Tuple


# ---------------------------------------------------------------------------
# 1. Verified Map Adjacency Graph (traced from 5100x3300 board_map.png)
# ---------------------------------------------------------------------------
# Undirected solid connection edges (Space_XXX <-> Space_YYY)
SOLID_EDGES: List[Tuple[str, str]] = [
    # --- North America ---
    ("Space_001", "Space_003"),  # Hudson Bay - York Factory
    ("Space_003", "Space_007"),  # York Factory - Cataraqui
    ("Space_003", "Space_018"),  # York Factory - Niagara
    ("Space_004", "Space_005"),  # Quebec & Montreal - Gulf of St. Lawrence
    ("Space_004", "Space_006"),  # Quebec & Montreal - Ile-aux-Noix
    ("Space_004", "Space_007"),  # Quebec & Montreal - Cataraqui
    ("Space_005", "Space_009"),  # Gulf of St. Lawrence - Cabot Strait
    ("Space_005", "Space_011"),  # Gulf of St. Lawrence - Louisbourg
    ("Space_006", "Space_007"),  # Ile-aux-Noix - Cataraqui
    ("Space_006", "Space_008"),  # Ile-aux-Noix - Champlain Valley
    ("Space_006", "Space_013"),  # Ile-aux-Noix - Albany
    ("Space_007", "Space_018"),  # Cataraqui - Niagara
    ("Space_008", "Space_012"),  # Champlain Valley - Oswego
    ("Space_008", "Space_013"),  # Champlain Valley - Albany
    ("Space_009", "Space_011"),  # Cabot Strait - Louisbourg
    ("Space_010", "Space_011"),  # Halifax - Louisbourg
    ("Space_010", "Space_015"),  # Halifax - Gulf of Maine
    ("Space_010", "Space_016"),  # Halifax - Northeast Channel
    ("Space_010", "Space_020"),  # Halifax - Georges Bank
    ("Space_011", "Space_016"),  # Louisbourg - Northeast Channel
    ("Space_011", "Space_017"),  # Louisbourg - Acadia
    ("Space_011", "Space_020"),  # Louisbourg - Georges Bank
    ("Space_012", "Space_018"),  # Oswego - Niagara
    ("Space_012", "Space_021"),  # Oswego - Allegheny
    ("Space_012", "Space_027"),  # Oswego - Cumberland
    ("Space_013", "Space_019"),  # Albany - Hudson Valley
    ("Space_014", "Space_015"),  # Mass. Bay - Gulf of Maine
    ("Space_014", "Space_020"),  # Mass. Bay - Georges Bank
    ("Space_014", "Space_028"),  # Mass. Bay - Northern Colonies
    ("Space_015", "Space_020"),  # Gulf of Maine - Georges Bank
    ("Space_016", "Space_017"),  # Northeast Channel - Acadia
    ("Space_016", "Space_020"),  # Northeast Channel - Georges Bank
    ("Space_018", "Space_021"),  # Niagara - Allegheny
    ("Space_018", "Space_023"),  # Niagara - Ohio Forks
    ("Space_019", "Space_027"),  # Hudson Valley - Cumberland
    ("Space_019", "Space_028"),  # Hudson Valley - Northern Colonies
    ("Space_020", "Space_022"),  # Georges Bank - Atlantic Passage
    ("Space_021", "Space_023"),  # Allegheny - Ohio Forks
    ("Space_021", "Space_027"),  # Allegheny - Cumberland
    ("Space_023", "Space_027"),  # Ohio Forks - Cumberland
    ("Space_027", "Space_028"),  # Cumberland - Northern Colonies
    ("Space_028", "Space_029"),  # Northern Colonies - Chesapeake
    # --- Caribbean ---
    ("Space_061", "Space_062"),  # Georgia - Carolinas
    ("Space_062", "Space_069"),  # Carolinas - Bahamas Run West
    ("Space_064", "Space_066"),  # Louisiana - St. James
    ("Space_064", "Space_067"),  # Louisiana - Panzacola
    ("Space_065", "Space_067"),  # San Agustin - Panzacola
    ("Space_065", "Space_069"),  # San Agustin - Bahamas Run West
    ("Space_066", "Space_069"),  # St. James - Bahamas Run West
    ("Space_066", "Space_071"),  # St. James - Cuba Passage
    ("Space_066", "Space_072"),  # St. James - Cuba Passage East
    ("Space_066", "Space_082"),  # St. James - Cayman Passage
    ("Space_068", "Space_069"),  # Bahamas Run North - Bahamas Run West
    ("Space_068", "Space_070"),  # Bahamas Run North - Bahamas Run
    ("Space_068", "Space_073"),  # Bahamas Run North - Caicos
    ("Space_069", "Space_070"),  # Bahamas Run West - Bahamas Run
    ("Space_069", "Space_072"),  # Bahamas Run West - Cuba Passage East
    ("Space_069", "Space_073"),  # Bahamas Run West - Caicos
    ("Space_069", "Space_076"),  # Bahamas Run West - Puerto Principe
    ("Space_070", "Space_073"),  # Bahamas Run - Caicos
    ("Space_071", "Space_072"),  # Cuba Passage - Cuba Passage East
    ("Space_071", "Space_082"),  # Cuba Passage - Cayman Passage
    ("Space_072", "Space_075"),  # Cuba Passage East - Havana
    ("Space_072", "Space_082"),  # Cuba Passage East - Cayman Passage
    ("Space_073", "Space_079"),  # Caicos - St. Domingue
    ("Space_075", "Space_076"),  # Havana - Puerto Principe
    ("Space_075", "Space_077"),  # Havana - Gulf of Cazones
    ("Space_075", "Space_081"),  # Havana - Santiago
    ("Space_075", "Space_082"),  # Havana - Cayman Passage
    ("Space_076", "Space_078"),  # Puerto Principe - Port de Paix
    ("Space_076", "Space_080"),  # Puerto Principe - Puerto Rico
    ("Space_076", "Space_081"),  # Puerto Principe - Santiago
    ("Space_077", "Space_081"),  # Gulf of Cazones - Santiago
    ("Space_078", "Space_079"),  # Port de Paix - St. Domingue
    ("Space_080", "Space_084"),  # Puerto Rico - Antigua
    ("Space_081", "Space_083"),  # Santiago - Jamaica
    ("Space_082", "Space_083"),  # Cayman Passage - Jamaica
    ("Space_084", "Space_086"),  # Antigua - Antilles Channel
    ("Space_084", "Space_087"),  # Antigua - Martinique
    ("Space_084", "Space_089"),  # Antigua - St. Lucia
    ("Space_085", "Space_087"),  # Guadeloupe - Martinique
    ("Space_086", "Space_087"),  # Antilles Channel - Martinique
    ("Space_086", "Space_089"),  # Antilles Channel - St. Lucia
    ("Space_087", "Space_089"),  # Martinique - St. Lucia
    ("Space_089", "Space_090"),  # St. Lucia - Barbados
    # --- India ---
    ("Space_092", "Space_093"),  # Plassey - West Bengal
    ("Space_092", "Space_094"),  # Plassey - Chandernagore
    ("Space_092", "Space_095"),  # Plassey - Hooghly River
    ("Space_092", "Space_100"),  # Plassey - Malacca Route
    ("Space_093", "Space_095"),  # West Bengal - Hooghly River
    ("Space_093", "Space_096"),  # West Bengal - Mangalore
    ("Space_093", "Space_097"),  # West Bengal - Midnapore
    ("Space_095", "Space_097"),  # Hooghly River - Midnapore
    ("Space_095", "Space_100"),  # Hooghly River - Malacca Route
    ("Space_096", "Space_101"),  # Mangalore - Malabar Coast
    ("Space_096", "Space_107"),  # Mangalore - Calicut
    ("Space_097", "Space_098"),  # Midnapore - Kurpa
    ("Space_097", "Space_099"),  # Midnapore - Calcutta
    ("Space_098", "Space_103"),  # Kurpa - Vellore
    ("Space_098", "Space_104"),  # Kurpa - Arcot
    ("Space_101", "Space_107"),  # Malabar Coast - Calicut
    ("Space_103", "Space_104"),  # Vellore - Arcot
    ("Space_103", "Space_105"),  # Vellore - Kanchipuram
    ("Space_103", "Space_111"),  # Vellore - Tiruchirappalli
    ("Space_104", "Space_105"),  # Arcot - Kanchipuram
    ("Space_105", "Space_106"),  # Kanchipuram - Madras
    ("Space_105", "Space_108"),  # Kanchipuram - Vandavasi
    ("Space_105", "Space_111"),  # Kanchipuram - Tiruchirappalli
    ("Space_105", "Space_112"),  # Kanchipuram - Karaikal
    ("Space_107", "Space_111"),  # Calicut - Tiruchirappalli
    ("Space_108", "Space_111"),  # Vandavasi - Tiruchirappalli
    ("Space_108", "Space_112"),  # Vandavasi - Karaikal
    ("Space_109", "Space_112"),  # Pondicherry - Karaikal
    ("Space_111", "Space_112"),  # Tiruchirappalli - Karaikal
]

# Dashed strategic / territory-fort connection arcs printed on board_map.png
DASHED_EDGES: List[Tuple[str, str]] = [
    # North America Fort/Territory strategic links
    ("Space_004", "Space_008"),  # Quebec & Montreal - Champlain Valley
    ("Space_004", "Space_010"),  # Quebec & Montreal - Halifax
    ("Space_008", "Space_028"),  # Champlain Valley - Northern Colonies
    ("Space_010", "Space_011"),  # Halifax - Louisbourg
    ("Space_010", "Space_028"),  # Halifax - Northern Colonies
    ("Space_023", "Space_028"),  # Ohio Forks - Northern Colonies
    # Caribbean Territory-to-Territory sea arcs
    ("Space_065", "Space_079"),  # San Agustin - St. Domingue
    ("Space_064", "Space_083"),  # Louisiana - Jamaica
    ("Space_085", "Space_090"),  # Guadeloupe - Barbados
    # India Territory-Fort/Naval strategic links
    ("Space_094", "Space_095"),  # Chandernagore - Hooghly River
    ("Space_095", "Space_099"),  # Hooghly River - Calcutta
    ("Space_104", "Space_106"),  # Arcot - Madras
    ("Space_104", "Space_109"),  # Arcot - Pondicherry
    ("Space_106", "Space_108"),  # Madras - Vandavasi
    ("Space_108", "Space_109"),  # Vandavasi - Pondicherry
]


# ---------------------------------------------------------------------------
# 2. Verified Card & Tile Artwork Metadata (from Vassal module images)
# ---------------------------------------------------------------------------

# Bonus War Tile special icon effects read directly from WarTile_*_Bonus-*.png
# Values: "damage_fort_or_return_squadron", "opponent_debt_1", "none"
BONUS_WAR_TILE_EFFECTS: Dict[str, str] = {
    # --- Britain: WSS ---
    "WarTile_WSS_BR-Bonus-UnitedParliament.png": "none",
    "WarTile_WSS_BR-Bonus-SavoyDefects.png": "none",
    "WarTile_WSS_BR-Bonus-Rooke.png": "none",
    "WarTile_WSS_BR-Bonus-PrizeHunting.png": "opponent_debt_1",
    "WarTile_WSS_BR-Bonus-PrinceEugene.png": "none",
    "WarTile_WSS_BR-Bonus-Marlborough.png": "none",
    "WarTile_WSS_BR-Bonus-LouisWilliam.png": "damage_fort_or_return_squadron",
    "WarTile_WSS_BR-Bonus-Leopold.png": "damage_fort_or_return_squadron",
    "WarTile_WSS_BR-Bonus-HuguenotRebels.png": "opponent_debt_1",
    "WarTile_WSS_BR-Bonus-Galway.png": "none",
    "WarTile_WSS_BR-Bonus-FootGuards.png": "none",
    "WarTile_WSS_BR-Bonus-Church.png": "none",
    # --- Britain: WAS ---
    "WarTile_WAS_BR-Bonus-Warren.png": "none",
    "WarTile_WAS_BR-Bonus-TreatyOfWarsaw.png": "none",
    "WarTile_WAS_BR-Bonus-Stair.png": "none",
    "WarTile_WAS_BR-Bonus-Seckendorff.png": "damage_fort_or_return_squadron",
    "WarTile_WAS_BR-Bonus-Lawrence.png": "damage_fort_or_return_squadron",
    "WarTile_WAS_BR-Bonus-KingGeorge2.png": "none",
    "WarTile_WAS_BR-Bonus-HungarianEnthusiasm.png": "opponent_debt_1",
    "WarTile_WAS_BR-Bonus-FrancoisDeBussy.png": "none",
    "WarTile_WAS_BR-Bonus-DeLorraine.png": "none",
    "WarTile_WAS_BR-Bonus-Clive.png": "none",
    "WarTile_WAS_BR-Bonus-ChaosInBavaria.png": "opponent_debt_1",
    "WarTile_WAS_BR-Bonus-Boscawen.png": "none",
    # --- Britain: 7YW ---
    "WarTile_7YW_BR-Bonus-Wolfe.png": "none",
    "WarTile_7YW_BR-Bonus-SepoyVeterans.png": "none",
    "WarTile_7YW_BR-Bonus-OldFritz.png": "none",
    "WarTile_7YW_BR-Bonus-MortaLaBestia.png": "none",
    "WarTile_7YW_BR-Bonus-Monkton.png": "damage_fort_or_return_squadron",
    "WarTile_7YW_BR-Bonus-Johnson.png": "opponent_debt_1",
    "WarTile_7YW_BR-Bonus-Granby.png": "none",
    "WarTile_7YW_BR-Bonus-DamnedAudacity.png": "opponent_debt_1",
    "WarTile_7YW_BR-Bonus-Coote.png": "none",
    "WarTile_7YW_BR-Bonus-Clive.png": "none",
    "WarTile_7YW_BR-Bonus-Bradstreet.png": "damage_fort_or_return_squadron",
    "WarTile_7YW_BR-Bonus-Amherst.png": "none",
    # --- Britain: AWI ---
    "WarTile_AWI_BR-Bonus-Stuart.png": "opponent_debt_1",
    "WarTile_AWI_BR-Bonus-Rodney.png": "none",
    "WarTile_AWI_BR-Bonus-Howe.png": "none",
    "WarTile_AWI_BR-Bonus-Hessians.png": "none",
    "WarTile_AWI_BR-Bonus-Cornwallis.png": "none",
    "WarTile_AWI_BR-Bonus-Cornplanter.png": "none",
    "WarTile_AWI_BR-Bonus-Coote.png": "none",
    "WarTile_AWI_BR-Bonus-Carleton.png": "none",
    "WarTile_AWI_BR-Bonus-Brant'sVolunteers.png": "opponent_debt_1",
    "WarTile_AWI_BR-Bonus-Arnold'sTreason.png": "damage_fort_or_return_squadron",
    "WarTile_AWI_BR-Bonus-AngloDutchConflict.png": "none",
    "WarTile_AWI_BR-Bonus-Andre.png": "damage_fort_or_return_squadron",
    # --- France: WSS ---
    "WarTile_WSS_FR-Bonus-Vendome.png": "none",
    "WarTile_WSS_FR-Bonus-UltimaRatioRegum.png": "damage_fort_or_return_squadron",
    "WarTile_WSS_FR-Bonus-Musketeers.png": "none",
    "WarTile_WSS_FR-Bonus-MaisonDuRoi.png": "none",
    "WarTile_WSS_FR-Bonus-DeVillars.png": "none",
    "WarTile_WSS_FR-Bonus-DeTesse.png": "opponent_debt_1",
    "WarTile_WSS_FR-Bonus-D'Estrees.png": "none",
    "WarTile_WSS_FR-Bonus-D'Artagnan.png": "none",
    "WarTile_WSS_FR-Bonus-CrackTroops.png": "damage_fort_or_return_squadron",
    "WarTile_WSS_FR-Bonus-CadizRelieved.png": "none",
    "WarTile_WSS_FR-Bonus-Boufflers.png": "opponent_debt_1",
    "WarTile_WSS_FR-Bonus-Berwick.png": "none",
    # --- France: WAS ---
    "WarTile_WAS_FR-Bonus-VonSchwerin.png": "damage_fort_or_return_squadron",
    "WarTile_WAS_FR-Bonus-Saxe.png": "none",
    "WarTile_WAS_FR-Bonus-OSullivan.png": "none",
    "WarTile_WAS_FR-Bonus-Nizam'sFavor.png": "opponent_debt_1",
    "WarTile_WAS_FR-Bonus-Murray.png": "none",
    "WarTile_WAS_FR-Bonus-Lowendal.png": "damage_fort_or_return_squadron",
    "WarTile_WAS_FR-Bonus-Frederick.png": "none",
    "WarTile_WAS_FR-Bonus-DeLaBourdonnais.png": "none",
    "WarTile_WAS_FR-Bonus-DeCoigny.png": "opponent_debt_1",
    "WarTile_WAS_FR-Bonus-Contades.png": "none",
    "WarTile_WAS_FR-Bonus-Castries.png": "none",
    "WarTile_WAS_FR-Bonus-BonnyPrinceCharlie.png": "none",
    # --- France: 7YW ---
    "WarTile_7YW_FR-Bonus-Villiers.png": "none",
    "WarTile_7YW_FR-Bonus-NawabsRally.png": "none",
    "WarTile_7YW_FR-Bonus-Montcalm.png": "none",
    "WarTile_7YW_FR-Bonus-MononAmbush.png": "damage_fort_or_return_squadron",
    "WarTile_7YW_FR-Bonus-Lally.png": "none",
    "WarTile_7YW_FR-Bonus-Hadik'sRaid.png": "opponent_debt_1",
    "WarTile_7YW_FR-Bonus-CoureursDeBois.png": "none",
    "WarTile_7YW_FR-Bonus-Chevert.png": "damage_fort_or_return_squadron",
    "WarTile_7YW_FR-Bonus-Castries.png": "none",
    "WarTile_7YW_FR-Bonus-Broglie.png": "none",
    "WarTile_7YW_FR-Bonus-Bougainville.png": "none",
    "WarTile_7YW_FR-Bonus-Beaujeu.png": "opponent_debt_1",
    # --- France: AWI ---
    "WarTile_AWI_FR-Bonus-Washington.png": "none",
    "WarTile_AWI_FR-Bonus-VonSteuben.png": "none",
    "WarTile_AWI_FR-Bonus-Rochambeau.png": "none",
    "WarTile_AWI_FR-Bonus-MorganRifles.png": "damage_fort_or_return_squadron",
    "WarTile_AWI_FR-Bonus-Lafayette.png": "none",
    "WarTile_AWI_FR-Bonus-Greene.png": "none",
    "WarTile_AWI_FR-Bonus-ERiverWind.png": "none",
    "WarTile_AWI_FR-Bonus-DeSuffren.png": "damage_fort_or_return_squadron",
    "WarTile_AWI_FR-Bonus-DeGrasse.png": "none",
    "WarTile_AWI_FR-Bonus-Castelnau.png": "opponent_debt_1",
    "WarTile_AWI_FR-Bonus-Bunker Hill.png": "opponent_debt_1",
    "WarTile_AWI_FR-Bonus-Arnold.png": "none",
}

# Exact verbatim Event Card text & attributes transcribed from Vassal Card-01..41 PNGs
EVENT_CARD_TEXT: Dict[int, Dict[str, Any]] = {
    1: {
        "faction": "Neutral",
        "tile_match_icon": None,
        "bonus_condition": "Mercantilism",
        "rules_text": "Place 1 Conflict marker in India for each Local Alliance you control there. Bonus: Damage an enemy Fort or shift a Cotton market in India.",
    },
    2: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "More Prestige spaces in Scotland and Ireland",
        "britain_text": "Unified Parliament reduces Scottish intrigue in Europe: 1 Diplomacy AP (unflagging in Europe only). Bonus: Score 2 VP.",
        "france_text": "Hapsburgs isolated: 2 Diplomacy AP. Bonus: Unflag a Political space in Europe (not in Spain or Austria).",
    },
    3: {
        "faction": "Neutral",
        "tile_match_icon": None,
        "bonus_condition": "Scholarship",
        "rules_text": "Remove 1 enemy flag, then 1 friendly flag, from Markets in the Caribbean. Bonus: Remove an additional enemy flag from a Market in the Caribbean.",
    },
    4: {
        "faction": "Neutral",
        "tile_match_icon": None,
        "bonus_condition": "Finance",
        "rules_text": "Unflag a Market whose removal does not Isolate any other Markets. Bonus: -2 Military AP to construct a new Squadron this AR. (This can result in the Construct Squadron action costing 0 Military AP.)",
    },
    5: {
        "faction": "Both",
        "tile_match_icon": "Military",
        "bonus_condition": "Mercantilism",
        "britain_text": "Anson returns with Spanish gold: Reduce your Debt by 2. Bonus: Add 1 FR Debt.",
        "france_text": "Cartagena disaster: Place a Conflict marker in a BR-flagged Market in the Caribbean. Bonus: 1 Diplomacy AP.",
    },
    6: {
        "faction": "Both",
        "tile_match_icon": "Diplomacy",
        "bonus_condition": "Mercantilism",
        "britain_text": "Four Mohawk Kings: Shift a Local Alliance in North America. Bonus: Immediately activate an Advantage you control in North America (ignoring Exhaustion).",
        "france_text": "Alliance with natives: 2 Economic AP (North America only). Bonus: Unflag a Local Alliance in North America.",
    },
    7: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "Governance",
        "britain_text": "Farnese clashes with France: Place 1 Conflict marker in Spain. Bonus: Remove a FR Bonus War tile from the next War (returning it to their pool).",
        "france_text": "Charles VI invests in the Netherlands: Unflag a space in the Dutch Republic. Bonus: 2 Diplomacy AP or 2 Economic AP in India.",
    },
    8: {
        "faction": "Neutral",
        "tile_match_icon": "Economic",
        "bonus_condition": "Finance",
        "rules_text": "Reduce your Debt by 2. Bonus: Reduce your Debt by an additional 1. If you are unable to reduce Debt, you may take 1 Economic AP for each Debt reduction not taken.",
    },
    9: {
        "faction": "Both",
        "tile_match_icon": "Military",
        "bonus_condition": "Style",
        "britain_text": "Hanover prestige enhanced: Shift a Political space in the German States. If both are now BR-flagged, score 2 VP. Bonus: 1 Diplomacy AP.",
        "france_text": "France brokers treaty: Shift Russia. If it's already FR-flagged, score 2 VP instead. Bonus: 1 Diplomacy AP.",
    },
    10: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "Style",
        "britain_text": "Protestant states wary: 2 Diplomacy AP (must be spent in the German States, Prussia, or the Dutch Republic). Bonus: 1 Diplomacy AP (Europe).",
        "france_text": "Catholic unity: Shift any Spain or Austria space. Bonus: If there are no BR flags in Spain and Austria, score 2 VP.",
    },
    11: {
        "faction": "Both",
        "tile_match_icon": "Economic",
        "bonus_condition": "Mercantilism",
        "britain_text": "Calico Act stimulates industry: 2 Economic AP; must be used to unflag Market(s). Bonus: You may score Cotton (as if in Global Demand).",
        "france_text": "Calico Act enriches smugglers: Unflag a Cotton Market. Bonus: Move a BR Squadron from the map to the Navy Box.",
    },
    12: {
        "faction": "Neutral",
        "tile_match_icon": "Military",
        "bonus_condition": "You have more Available Debt than your opponent",
        "rules_text": "Your opponent must damage a Fort, remove a Squadron (to Navy Box), or remove a Bonus War Tile from the next War (returning it to their pool). Bonus: Your opponent must do so again (does not have to be the same choice).",
    },
    13: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "Governance",
        "britain_text": "\"Not One Englishman\": 2 Economic AP. Must be spent to flag Market(s) next to a BR-flagged Market. Bonus: 1 Economic AP, similarly restricted.",
        "france_text": "Fleury's masterpiece: Shift an Alliance space in Austria, the Dutch Republic, or Spain. Bonus: If both Savoy and Sardinia are FR-flagged, score 3 VP.",
    },
    14: {
        "faction": "Both",
        "tile_match_icon": "Economic",
        "bonus_condition": None,
        "britain_text": "Famine weakens Jacobites: Unflag a FR space in Ireland or Scotland.",
        "france_text": "Grain shipments from America: Draw one Bonus War Tile for each space you control in Ireland, and add them to the Jacobite Rebellion theater in the next War.",
    },
    15: {
        "faction": "Neutral",
        "tile_match_icon": None,
        "bonus_condition": "You have more Available Debt than your opponent",
        "rules_text": "Reduce your opponent's Debt Limit by one. If your opponent was at Debt Limit, reduce their Debt by one as well, then score 1 VP. Bonus: Reduce your own Debt by 2.",
    },
    16: {
        "faction": "Neutral",
        "tile_match_icon": None,
        "bonus_condition": "More total Bonus War Tiles in next War",
        "rules_text": "Slaves desert plantations: Place 1 Conflict marker in a Market in the Caribbean. Bonus: Place 1 additional Conflict marker as above.",
    },
    17: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "Style",
        "britain_text": "Bourbon-Hapsburg tension: This AR, FR-flagged spaces in Spain or Austria cost 1 less Diplomacy AP for you to unflag. Bonus: 1 Diplomacy AP.",
        "france_text": "Bourbon family ties: Refresh up to two Advantages in Europe. Bonus: 2 Diplomacy AP in Spain and/or Austria.",
    },
    18: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": None,
        "britain_text": "Others encouraged: Place the Byng marker in any theater that counts Naval Strength in the next War.",
        "france_text": "Autres ne sont pas encouragés: Remove one BR Squadron from the map or the Navy Box and place it on the Turn Track (on the next peace turn). On that turn's Reset Phase, return it to the Navy Box.",
    },
    19: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "Style",
        "britain_text": "Huguenot refugees bring their crafts: You may put Fur or Cotton into Global Demand. Bonus: 1 Economic AP.",
        "france_text": "Dominance of fashion: 1 Diplomacy AP in Europe. Bonus: 2 more Diplomacy AP in Europe.",
    },
    20: {
        "faction": "Neutral",
        "tile_match_icon": None,
        "bonus_condition": "Mercantilism",
        "rules_text": "Take control of one Local Alliance space in India — OR — place 2 Conflict markers in unprotected spaces in India. Bonus: 2 Economic AP in India.",
    },
    21: {
        "faction": "Neutral",
        "tile_match_icon": "Diplomacy",
        "bonus_condition": "Scholarship",
        "rules_text": "Arrangement with Qing: Draw a new Global Demand tile, then replace one of this turn's Global Demand tiles with the new one. Bonus: 2 Economic AP in India.",
    },
    22: {
        "faction": "Both",
        "tile_match_icon": "Diplomacy",
        "bonus_condition": "Governance",
        "britain_text": "British intervene: Shift Sardinia or Savoy. Bonus: Score 1 VP if France has no Squadrons in Europe.",
        "france_text": "British vacillate: Unflag a Political space in Europe. Bonus: Score 1 VP if Britain has no flags in Spain.",
    },
    23: {
        "faction": "Neutral",
        "tile_match_icon": "Economic",
        "bonus_condition": "You have at least 3 more Available Debt than your opponent",
        "rules_text": "For each Debt your opponent has in excess of yours (up to 4), score 1 VP. Bonus: Unflag an opposing Political space in Europe.",
    },
    24: {
        "faction": "Neutral",
        "tile_match_icon": None,
        "bonus_condition": "You have more Available Debt than your opponent",
        "rules_text": "1 Economic AP. Bonus: 2 Economic AP in the Caribbean.",
    },
    25: {
        "faction": "Both",
        "tile_match_icon": "Diplomacy",
        "bonus_condition": "Governance",
        "britain_text": "British naval prowess: Remove a BR Squadron from the map or Navy Box to score 2 VP. It returns to Navy Box on the next peace turn. Bonus: Build a Squadron then take 1 Debt or, if you have any, lose 1 TRP.",
        "france_text": "France advances Med interests: Shift a Spain space. Bonus: 1 Diplomacy AP.",
    },
    26: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "Style",
        "britain_text": "Versailles cost overruns: Increase FR Debt by 1. Bonus: Increase FR Debt by another 2.",
        "france_text": "Salon impresses envoys: 2 Diplomacy AP in Europe. Bonus: 2 additional Diplomacy AP in Europe.",
    },
    27: {
        "faction": "Neutral",
        "tile_match_icon": "Economic",
        "bonus_condition": None,
        "rules_text": "Place up to 2 Conflict markers in Markets or Political spaces in India.",
    },
    28: {
        "faction": "Both",
        "tile_match_icon": "Military",
        "bonus_condition": "Governance",
        "britain_text": "Acadians expelled: Place a Conflict marker in a Fish Market. Bonus: 2 Military AP in North America.",
        "france_text": "Raids on Halifax: Place a Conflict marker in a BR-flagged Market. Bonus: 2 Economic AP in North America.",
    },
    29: {
        "faction": "Both",
        "tile_match_icon": "Military",
        "bonus_condition": "Finance",
        "britain_text": "British strengthen ties with Russia: Gain 2 TRP. Bonus: Shift Russia.",
        "france_text": "Lorraine secured: Score 2 VP. Bonus: Shift Russia or Sweden.",
    },
    30: {
        "faction": "Neutral",
        "tile_match_icon": "Economic",
        "bonus_condition": "Finance",
        "rules_text": "2 Economic AP. Bonus: 1 additional Economic AP, and reduce your Debt by 1.",
    },
    31: {
        "faction": "Both",
        "tile_match_icon": "Military",
        "bonus_condition": "Mercantilism",
        "britain_text": "Crisis resolved: 2 Diplomacy AP or 2 Economic AP. Bonus: Score 2 VP per BR-flagged alliance space in Spain, then remove those flags.",
        "france_text": "British dispute territory with Spain: Displace a BR Squadron to Navy Box. Bonus: Construct a Squadron.",
    },
    32: {
        "faction": "Neutral",
        "tile_match_icon": None,
        "bonus_condition": "More total Bonus War Tiles in next War",
        "rules_text": "Place a Conflict marker in a Caribbean Sugar Market. Bonus: Place Conflict markers in 2 additional such Markets. Conflict markers placed by this event cost 1 extra MP to remove.",
    },
    33: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "Style",
        "britain_text": "Debate societies infiltrated: Place 1 Conflict marker in the Northern Colonies sub-region. Bonus: If there are more BR than FR flags in North America, score 3 VP.",
        "france_text": "Loges energize politics: Activate an Advantage you control outside Europe (ignore Exhaustion). Bonus: 2 Diplomacy AP.",
    },
    34: {
        "faction": "Both",
        "tile_match_icon": "Diplomacy",
        "bonus_condition": "You have more Available Debt than your opponent",
        "britain_text": "Salt tax unrest: Exhaust up to 2 Advantages (BR player's choice). They do not take effect. Bonus: 2 Economic AP.",
        "france_text": "Salt tax permanently reformed: 2 Economic AP. Bonus: Score 2 VP (or 3 VP, if you have the Governance keyword).",
    },
    35: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "Governance",
        "britain_text": "Jesuit haciendas dissolve: Unflag a Sugar Market. Bonus: 3 Economic AP (Caribbean only).",
        "france_text": "Jesuit liabilities made good: Reduce your Debt by 2. Bonus: Score 2 VP.",
    },
    36: {
        "faction": "Neutral",
        "tile_match_icon": None,
        "bonus_condition": "Scholarship",
        "rules_text": "Reduce your Debt by 2. Bonus: 3 Economic AP.",
    },
    37: {
        "faction": "Neutral",
        "tile_match_icon": "Economic",
        "bonus_condition": "You have at least 3 more Available Debt than your opponent",
        "rules_text": "If you have more Available Debt than opponent, receive 3 Economic AP (must be used to unflag Markets). Bonus: Score 2 VP.",
    },
    38: {
        "faction": "Neutral",
        "tile_match_icon": "Military",
        "bonus_condition": None,
        "rules_text": "If you have more combined Squadrons, Forts, and Local Alliances in India than your opponent does, score 3 VP.",
    },
    39: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "Mercantilism",
        "britain_text": "Stamp Act deters smuggling: Reduce your Debt by 2. Bonus: 2 Economic AP.",
        "france_text": "Stamp rule enrages colonists: Place 1 Conflict marker in the Northern Colonies sub-region. Bonus: Place 3 instead.",
    },
    40: {
        "faction": "Both",
        "tile_match_icon": "Diplomacy",
        "bonus_condition": "Mediterranean Intrigue",
        "britain_text": "Spain concedes Egmont: If there is a BR-flagged space in Spain, score 1 VP. Bonus: Unflag a space in Spain.",
        "france_text": "France tips balance: Receive 1 Military AP for each FR flag in Spain. Bonus: Remove a BR Squadron from the game.",
    },
    41: {
        "faction": "Both",
        "tile_match_icon": None,
        "bonus_condition": "Mercantilism",
        "britain_text": "Cook maps the Pacific: 1 Economic AP for every 2 Squadrons you have on the map or in Navy Box. Bonus: Draw a Bonus War Tile.",
        "france_text": "Bougainville's circumnavigation: Add a Squadron to the Navy Box. Bonus: Reduce your Debt by 2.",
    },
}

# Exact verbatim Ministry Card metadata transcribed from Vassal Ministry card images (M-1..M-26)
MINISTRY_CARD_META: Dict[str, Dict[str, Any]] = {
    "The Cardinal Ministers": {
        "card_id": "M-1",
        "available_eras": ["Succession"],
        "keywords": ["Governance"],
        "remove_after_play": False,
        "rules_text": "Once per turn, at the start of an Action Round in which your Investment Tile has any Diplomatic Action, that Action confers 1 extra Diplomacy AP for each of the following you control (max 3): Savoy, Sardinia, and each Prestige space in Spain and Austria.",
    },
    "John Law": {
        "card_id": "M-2",
        "available_eras": ["Succession"],
        "keywords": ["Finance"],
        "remove_after_play": False,
        "rules_text": "At the end of each Peace turn, reduce your Debt by 1 (or 2, if you control any spaces in Scotland).",
    },
    "Court of the Sun King": {
        "card_id": "M-3",
        "available_eras": ["Succession"],
        "keywords": ["Style", "Scholarship"],
        "remove_after_play": False,
        "rules_text": "The Award for Europe is worth 1 extra VP to you.",
    },
    "Jacobite Uprisings": {
        "card_id": "M-4",
        "available_eras": ["Succession", "Empire", "Revolution"],
        "keywords": [],
        "remove_after_play": False,
        "conditional_removal": "Immediately remove this card from the game after BR play of the Papacy-Hanover Negotiations Ministry card, or after a Jacobite Defeat war result.",
        "rules_text": "Once per turn, you may use Military AP to shift spaces in Scotland and/or Ireland. Once per turn, on a different Action Round, you may spend 3 Military AP to score 1 VP (max 4) for each FR-flagged such space and Jacobite Victory marker. Immediately remove this card from the game after BR play of the Papacy-Hanover Negotiations Ministry card, or after a Jacobite Defeat war result.",
    },
    "Robert Walpole": {
        "card_id": "M-5",
        "available_eras": ["Succession"],
        "keywords": ["Governance"],
        "remove_after_play": False,
        "rules_text": "Once per turn, you may draw one Event card, then discard one Event card.",
    },
    "Jonathan Swift": {
        "card_id": "M-6",
        "available_eras": ["Succession"],
        "keywords": ["Style"],
        "remove_after_play": False,
        "rules_text": "Spaces in Ireland and Scotland cost you 1 less Diplomacy AP to flag. If you control any spaces in Ireland, your Minor Diplomatic Actions may be used to remove FR flags in Europe.",
    },
    "East India Company": {
        "card_id": "M-7",
        "available_eras": ["Succession", "Empire"],
        "keywords": ["Mercantilism"],
        "remove_after_play": False,
        "rules_text": "During the Scoring Phase, score 1 VP for each of the following unexhausted Advantages you control (maximum 3): Textiles, Silk, Fruit, Fur Trade, Rum.",
    },
    "Bank of England": {
        "card_id": "M-8",
        "available_eras": ["Succession"],
        "keywords": ["Finance"],
        "remove_after_play": False,
        "rules_text": "Once per turn, you may increase your Debt Limit by 1. Once per turn, you may play an Economic event even if your selected Investment Tile does not have an Economic Major Action. (It still must have the Event symbol.)",
    },
    "New World Huguenots": {
        "card_id": "M-9",
        "available_eras": ["Succession"],
        "keywords": ["Mercantilism"],
        "remove_after_play": False,
        "rules_text": "Once per turn, during a FR Action Round, place 1 Huguenots marker in one FR-flagged Territory in N. America or the Caribbean where there isn't one already. A Huguenots marker increases its space's CP cost by 1. It may be flipped once per game to reduce the Economic AP cost of a Market in its Region by 1. It is permanently removed if its space becomes BR-flagged.",
    },
    "Edmond Halley": {
        "card_id": "M-10",
        "available_eras": ["Succession"],
        "keywords": ["Scholarship"],
        "remove_after_play": False,
        "rules_text": "Once per turn, you may spend 2 Military AP to build a Squadron (instead of the usual 4). Once per turn, if you have a Squadron in Europe, you may discard an Event card from your hand and take 1 TRP.",
    },
    "Choiseul": {
        "card_id": "M-11",
        "available_eras": ["Empire"],
        "keywords": ["Governance", "Finance"],
        "remove_after_play": False,
        "rules_text": "Once per turn, when taking a Military action, you receive 1 extra Military AP that you may spend on Bonus War Tiles or deploying Squadrons (only). Once per turn, if you have a Squadron in North America, you may pay 2 Military AP to construct a new Squadron (instead of the usual 4).",
    },
    "Dupleix": {
        "card_id": "M-12",
        "available_eras": ["Empire"],
        "keywords": ["Mercantilism"],
        "remove_after_play": False,
        "rules_text": "The Awards for India, Cotton, and Spice are worth 1 extra TRP to you.",
    },
    "Pompadour & Du Barry": {
        "card_id": "M-13",
        "available_eras": ["Empire", "Revolution"],
        "keywords": ["Style"],
        "remove_after_play": False,
        "rules_text": "The first time each Action Round that you exhaust an Advantage in Europe, gain 1 TRP.",
    },
    "Voltaire": {
        "card_id": "M-14",
        "available_eras": ["Empire", "Revolution"],
        "keywords": ["Scholarship"],
        "remove_after_play": False,
        "rules_text": "When the Europe Award is given, gain 1 TRP for each multi-space country in which you control a Prestige space (max 3).",
    },
    "Pitt the Elder": {
        "card_id": "M-15",
        "available_eras": ["Empire"],
        "keywords": ["Governance"],
        "remove_after_play": False,
        "rules_text": "Once per turn, when taking a Diplomatic action, you receive 1 extra Diplomacy AP that you may spend on shifting non-Prestige Political spaces. Once per turn, you may pay 2 Military AP to construct a new Squadron (instead of the usual 4).",
    },
    "Charles Hanbury Williams": {
        "card_id": "M-16",
        "available_eras": ["Empire"],
        "keywords": ["Style"],
        "remove_after_play": False,
        "rules_text": "Once per turn, FR-flagged spaces in Prussia, German States, and Russia cost you 1 less Diplomacy AP to unflag for one Action Round.",
    },
    "Merchant Banks": {
        "card_id": "M-17",
        "available_eras": ["Empire", "Revolution"],
        "keywords": ["Finance"],
        "remove_after_play": False,
        "rules_text": "Ignore the first 2 Debt you take as Economic AP each Peace turn, provided you use the Debt. (If this ability is available, you may use it even while at your Debt Limit.)",
    },
    "Samuel Johnson": {
        "card_id": "M-18",
        "available_eras": ["Empire", "Revolution"],
        "keywords": ["Scholarship"],
        "remove_after_play": False,
        "rules_text": "The Award for Europe is worth 1 extra VP to you, and 1 less VP to France (minimum 0).",
    },
    "James Watt": {
        "card_id": "M-19",
        "available_eras": ["Revolution"],
        "keywords": ["Scholarship"],
        "remove_after_play": False,
        "rules_text": "If you are forced to take Debt in excess of your Debt Limit, your opponent scores no VP. The first time each Action Round your opponent exhausts an Advantage, gain 1 TRP.",
    },
    "Papacy-Hanover Negotiations": {
        "card_id": "M-20",
        "available_eras": ["Revolution"],
        "keywords": ["Style"],
        "remove_after_play": False,
        "rules_text": "Remove the Jacobite Uprisings Ministry card from the game. Once per turn, when taking a Diplomatic action, you receive 2 Diplomacy AP usable only to shift spaces in Scotland and Ireland.",
    },
    "Townshend Acts": {
        "card_id": "M-21",
        "available_eras": ["Revolution"],
        "keywords": ["Mercantilism"],
        "remove_after_play": False,
        "rules_text": "Once per turn, at the start of an Action Round, place the Townshend Acts marker on a commodity on the Global Demand display. You may use Minor Actions to unflag that commodity's Markets this turn.",
    },
    "Edmund Burke": {
        "card_id": "M-22",
        "available_eras": ["Revolution"],
        "keywords": ["Governance"],
        "remove_after_play": False,
        "rules_text": "Major Diplomatic Actions spent entirely in Europe are worth up to 2 extra Diplomacy AP: one for each Ireland space you control. Sons of Liberty and USA spaces cost 1 less Diplomacy AP for you to shift.",
    },
    "Turgot": {
        "card_id": "M-23",
        "available_eras": ["Revolution"],
        "keywords": ["Finance", "Style"],
        "remove_after_play": False,
        "rules_text": "The first Debt you take each Action Round is worth 1 extra Action Point, provided you have more Available Debt than the British.",
    },
    "North American Trade": {
        "card_id": "M-24",
        "available_eras": ["Revolution"],
        "keywords": ["Mercantilism"],
        "remove_after_play": False,
        "rules_text": "If you control more Fur and Fish Markets (combined) than your opponent at the start of your Action Round, your Economic Major and Minor Actions are worth 1 extra Economic AP. Refresh your Huguenots markers, if you have any on the map.",
    },
    "Marquis de Condorcet": {
        "card_id": "M-25",
        "available_eras": ["Revolution"],
        "keywords": ["Governance"],
        "remove_after_play": False,
        "rules_text": "Once per turn, at the start of your Action Round, you can play an Event even if your selected Investment Tile does not have an event symbol. You must still match the Event's type, if it has one, to the Major Action on your Investment Tile.",
    },
    "Lavoisier": {
        "card_id": "M-26",
        "available_eras": ["Revolution"],
        "keywords": ["Scholarship"],
        "remove_after_play": False,
        "rules_text": "On any Action Round you play an Event with a Bonus effect, and you receive that Bonus effect, your Major and Minor Actions from Investment tiles are worth 1 extra Action Point.",
    },
}


# ---------------------------------------------------------------------------
# Helper: Parse Vassal Trait Chain
# ---------------------------------------------------------------------------

def parse_vassal_piece(text: str) -> Tuple[Dict[str, str], List[str], str]:
    if not text:
        return {}, [], ""
    idx = text.find("piece;")
    if idx == -1:
        return {}, [], ""
    def_part = text[:idx]
    rest = text[idx:]
    m = re.search(r"(?<!\\)/", rest)
    if not m:
        return {}, [], ""
    piece_def = rest[: m.start()]
    state_part = rest[m.end() :]
    traits = [t.rstrip("\\").replace("+/null/", "") for t in def_part.split("\t")]
    states = [s.rstrip("\\") for s in state_part.split("\t")]
    kv: Dict[str, str] = {}
    protos: List[str] = []
    for t, st in zip(traits, states):
        if t.startswith("mark;"):
            kv[t[5:]] = st
        elif t.startswith("prototype;"):
            protos.append(t[10:])
    return kv, protos, piece_def


def build_adjacency_map(edges: List[Tuple[str, str]]) -> Dict[str, List[str]]:
    adj: Dict[str, set] = {}
    for a, b in edges:
        adj.setdefault(a, set()).add(b)
        adj.setdefault(b, set()).add(a)
    return {k: sorted(v) for k, v in adj.items()}


# ---------------------------------------------------------------------------
# Task 1: Enrich data/spaces.json
# ---------------------------------------------------------------------------

def parse_vassal_region_label(raw_name: str) -> Dict[str, Any]:
    """
    Parses Vassal region labels such as:
      'Cataraqui (Furs: 2)' -> name='Cataraqui', detail='Furs', cost=2
      'Ireland (Alliance: 2)' -> name='Ireland', detail='Alliance', cost=2
      'Hudson Bay (Territory)' -> name='Hudson Bay', detail='Territory', cost=1
      'Cabot Strait (Naval)' -> name='Cabot Strait', detail='Naval', cost=None
      'Sweden (Alliance • Prestige: 2)' -> name='Sweden', detail='Alliance • Prestige', cost=2
    """
    cleaned = raw_name.replace("\u00a0", " ").strip()
    m = re.match(r"^(.+?)\s*\(([^)]+)\)$", cleaned)
    if not m:
        return {"base_name": cleaned, "detail": "", "cost": None}
    base = m.group(1).strip()
    paren = m.group(2).strip()
    cost = None
    detail = paren
    if ":" in paren:
        left, right = paren.split(":", 1)
        detail = left.strip()
        try:
            cost = int(right.strip())
        except ValueError:
            cost = None
    elif paren == "Territory":
        cost = 1
    return {"base_name": base, "detail": detail, "cost": cost}


def build_spaces_json(root: ET.Element, board_data: Dict[str, Any]) -> Dict[str, Any]:
    map_zones = {
        "North America",
        "Europe",
        "Caribbean",
        "India",
        "Turn Track",
        "General Records Track",
        "Global Demand",
        "Navy Box",
        "Initiative Box",
    }
    vassal_regions: List[Dict[str, Any]] = []
    zone_paths: Dict[str, str] = {}
    for z in root.iter("VASSAL.build.module.map.boardPicker.board.mapgrid.Zone"):
        zname = z.attrib.get("name", "")
        if zname in map_zones:
            zone_paths[zname] = z.attrib.get("path", "")
            for r in z.iter("VASSAL.build.module.map.boardPicker.board.Region"):
                vassal_regions.append(
                    {
                        "zone": zname,
                        "name": r.attrib.get("name", "").replace("\u00a0", " "),
                        "x": int(r.attrib.get("originx", 0)),
                        "y": int(r.attrib.get("originy", 0)),
                    }
                )

    setup_pieces: List[Dict[str, Any]] = []
    for s in root.iter("VASSAL.build.module.map.SetupStack"):
        if s.attrib.get("owningBoard") == "Map":
            x = int(s.attrib.get("x", 0))
            y = int(s.attrib.get("y", 0))
            for p in s.iter("VASSAL.build.widget.PieceSlot"):
                ename = p.attrib.get("entryName", "")
                kv, protos, _ = parse_vassal_piece(p.text or "")
                setup_pieces.append({"x": x, "y": y, "entry": ename, "kv": kv, "protos": protos})

    solid_adj = build_adjacency_map(SOLID_EDGES)
    dashed_adj = build_adjacency_map(DASHED_EDGES)

    # Disambiguation overrides for multi-space countries where Vassal reuses identical region names
    disambiguated_names = {
        "Space_025": ("USA (Prestige 2)", "USA_Flags_Only"),
        "Space_026": ("USA (Prestige 3)", "USA_Flags_Only"),
        "Space_024": ("Sons of Liberty", "Revolution"),
        "Space_032": ("Scotland (Alliance)", None),
        "Space_033": ("Scotland (Prestige)", None),
        "Space_035": ("Ireland (Alliance)", None),
        "Space_036": ("Ireland (Prestige)", None),
        "Space_037": ("Prussia (Alliance)", None),
        "Space_038": ("Prussia (Prestige)", None),
        "Space_039": ("Dutch Republic (Alliance)", None),
        "Space_040": ("Dutch Republic (Prestige)", None),
        "Space_041": ("Prussia Empire+ (Alliance)", "Empire+"),
        "Space_042": ("Prussia Empire+ (Prestige)", "Empire+"),
        "Space_046": ("German States • Saxony (Alliance 2)", None),
        "Space_047": ("German States • Saxony (Alliance 3)", None),
        "Space_049": ("Austria (Alliance 2)", None),
        "Space_050": ("Austria (Prestige Top)", None),
        "Space_053": ("Austria (Alliance 3)", None),
        "Space_054": ("Austria (Prestige Bottom)", None),
        "Space_051": ("Spain (Alliance Top)", None),
        "Space_052": ("Spain (Prestige 2)", None),
        "Space_057": ("Spain (Alliance Bottom)", None),
        "Space_058": ("Spain (Prestige 3)", None),
    }

    commodity_protos = {"Fur": "Furs", "Fish": "Fish", "Tobacco": "Tobacco", "Sugar": "Sugar", "Cotton": "Cotton", "Spice": "Spice"}
    align_map = {"2": "Britain", "3": "France", "5": "Spain"}
    space_piece_entries = {
        "Territory",
        "Market",
        "Local Alliance",
        "Fort",
        "Alliance",
        "Prestige Space",
        "Alliance • Prestige Space",
        "Naval Space",
    }

    used_vassal_indices = set()
    enriched_spaces: List[Dict[str, Any]] = []
    flagged_spaces: List[Dict[str, Any]] = []

    all_board_spaces = [sp for reg_list in board_data["regions"].values() for sp in reg_list]
    for sp in all_board_spaces:
        sid = sp["id"]
        cx, cy = sp["center"]["x"], sp["center"]["y"]
        region = sp["region"]

        # Find nearest Vassal Region
        best_r_idx, best_r, best_r_dist = None, None, 1e9
        for idx, vr in enumerate(vassal_regions):
            d = math.hypot(cx - vr["x"], cy - vr["y"])
            if d < best_r_dist:
                best_r_dist = d
                best_r_idx = idx
                best_r = vr

        # Find nearest SetupStack space piece
        best_p, best_p_dist = None, 1e9
        for p in setup_pieces:
            if p["entry"] in space_piece_entries:
                d = math.hypot(cx - p["x"], cy - p["y"])
                if d < best_p_dist:
                    best_p_dist = d
                    best_p = p

        needs_verify = False
        verify_note = None
        vassal_name = None
        vassal_dist = None

        if best_r is not None and best_r_dist <= 45.0:
            used_vassal_indices.add(best_r_idx)
            vassal_name = best_r["name"]
            vassal_dist = round(best_r_dist, 1)

        # Build metadata by region type
        if region.startswith("Track_"):
            category = "Track"
            cost = None
            starting_alignment = "Neutral"
            commodity = None
            is_prestige = False
            era_restriction = None
            war_theaters: List[str] = []
            connected_advantage = None

            hint = sp.get("hint", "")
            if region == "Track_General_Records":
                sub_category = "General_Records"
                num_str = hint.replace("GR_", "")
                name = f"General Records {num_str}"
                if vassal_name != num_str:
                    needs_verify = True
                    verify_note = f"Expected General Records {num_str}, matched Vassal '{vassal_name}'"
            elif region == "Track_Turn":
                if hint == "Initiative":
                    sub_category = "Initiative"
                    name = "Initiative Box"
                    # Initiative Box is a Zone in Vassal (not a Region), with SetupStack at (580, 3073)
                    vassal_name = "Zone: Initiative Box"
                    vassal_dist = round(math.hypot(cx - 580, cy - 3073), 1)
                    starting_alignment = "France"  # SetupStack: Initiative (French)
                elif hint.startswith("Peace_"):
                    sub_category = "Peace_Turn"
                    name = vassal_name or hint.replace("_", " ")
                elif hint.startswith("War_"):
                    sub_category = "War_Turn"
                    name = vassal_name or hint.replace("_", " ")
                else:
                    sub_category = "Turn_Track"
                    name = vassal_name or hint
            else:
                # Track_Global_Demand (6 commodities x 3 eras table cells)
                sub_category = "Global_Demand"
                parts = hint.split("_")  # GD_<Commodity>_<Era>
                if len(parts) == 3:
                    commodity = "Furs" if parts[1] == "Fur" else parts[1]
                    era_restriction = parts[2]
                    name = f"Global Demand: {commodity} ({parts[2]})"
                else:
                    name = hint or sid
                needs_verify = True
                verify_note = (
                    "Vassal buildFile.xml defines 3 header slots (Global Demand 1/2/3) rather than "
                    "the 18 printed table cells; mapped directly to the 6-commodity x 3-era grid."
                )
        else:
            # Playable Map Space (112 spaces)
            parsed = parse_vassal_region_label(vassal_name or "")
            name = parsed["base_name"] if vassal_name else sid
            era_restriction = None
            if sid in disambiguated_names:
                name, era_restriction = disambiguated_names[sid]

            if vassal_name is None:
                needs_verify = True
                verify_note = "No Vassal Region found within 45px."

            protos = best_p["protos"] if (best_p and best_p_dist <= 45.0) else []
            kv = best_p["kv"] if (best_p and best_p_dist <= 45.0) else {}
            piece_entry = best_p["entry"] if (best_p and best_p_dist <= 45.0) else ""

            if best_p is None or best_p_dist > 45.0:
                needs_verify = True
                verify_note = (verify_note + " " if verify_note else "") + "No SetupStack piece matched within 45px."

            # Category & Sub-category
            if piece_entry == "Market" or sp["shape"] == "Circle":
                category = "Market"
                sub_category = "Market"
            elif piece_entry == "Naval Space" or parsed["detail"] == "Naval":
                category = "Naval"
                sub_category = "Naval"
            elif piece_entry == "Fort" or parsed["detail"] == "Fort":
                category = "Fort"
                sub_category = "Fort"
            elif piece_entry == "Territory" or parsed["detail"] == "Territory":
                # Territories are square fortified colonial/strategic hubs (cost 1)
                category = "Fort"
                sub_category = "Territory"
            else:
                category = "Political"
                if piece_entry == "Local Alliance":
                    sub_category = "Local_Alliance"
                elif piece_entry == "Prestige Space":
                    sub_category = "Prestige"
                elif piece_entry == "Alliance • Prestige Space":
                    sub_category = "Alliance_Prestige"
                else:
                    sub_category = "Alliance"

            cost = parsed["cost"]
            starting_alignment = align_map.get(kv.get("StartingFlag", "1"), "Neutral")
            is_prestige = ("Prestige Spaces" in protos) or ("Prestige" in parsed["detail"])
            connected_advantage = kv.get("AdvantageName") or None

            # Commodity from prototype or region label
            commodity = None
            for p_key, c_val in commodity_protos.items():
                if p_key in protos:
                    commodity = c_val
                    break
            if commodity is None and parsed["detail"] in ("Furs", "Fish", "Tobacco", "Sugar", "Cotton", "Spice"):
                commodity = parsed["detail"]

            # War theaters from Flag_<War><Theater> prototypes
            war_theaters = sorted(
                [p[5:] for p in protos if re.match(r"^Flag_(WSS|WAS|7YW|AWI)\d+$", p)]
            )

            # Flag multi-space country slots or Chesapeake (commodity-less Market) for human awareness if helpful
            if sid == "Space_029":
                verify_note = "Chesapeake is a commodity-less Market (linked to Wheat Advantage) per board and Vassal XML."

        entry = {
            "id": sid,
            "name": name,
            "vassal_region_name": vassal_name,
            "vassal_match_distance_px": vassal_dist,
            "region": region,
            "category": category,
            "sub_category": sub_category,
            "shape": sp["shape"],
            "control_cost": cost,
            "starting_alignment": starting_alignment,
            "commodity": commodity,
            "is_prestige": is_prestige,
            "era_restriction": era_restriction,
            "war_theaters": war_theaters,
            "connected_advantage": connected_advantage,
            "adjacent_spaces": solid_adj.get(sid, []),
            "dashed_connections": dashed_adj.get(sid, []),
            "center": sp["center"],
            "bounds": sp["bounds"],
            "needs_manual_verification": needs_verify,
        }
        if "polygon_points_local" in sp:
            entry["polygon_points_local"] = sp["polygon_points_local"]
        if verify_note:
            entry["verification_note"] = verify_note

        enriched_spaces.append(entry)
        if needs_verify:
            flagged_spaces.append({"id": sid, "name": name, "region": region, "note": verify_note})

    # Catalog all Vassal board spaces NOT in board_spaces.json (Navy Box, Advantages, Awards, Track extras)
    missing_vassal: List[Dict[str, Any]] = []
    if "Navy Box" in zone_paths:
        pts = [tuple(map(int, p.split(","))) for p in zone_paths["Navy Box"].split(";") if "," in p]
        xs = [p[0] for p in pts]
        ys = [p[1] for p in pts]
        missing_vassal.append(
            {
                "name": "Navy Box",
                "type": "Box",
                "region": "Global",
                "center": {"x": round((min(xs) + max(xs)) / 2.0, 1), "y": round((min(ys) + max(ys)) / 2.0, 1)},
                "bounds": {"left": min(xs), "top": min(ys), "width": max(xs) - min(xs), "height": max(ys) - min(ys)},
                "note": "Defined as a Zone polygon in Vassal buildFile.xml; holds reserve/built Naval Squadrons.",
            }
        )

    for idx, vr in enumerate(vassal_regions):
        if idx in used_vassal_indices:
            continue
        rname = vr["name"]
        if "(Advantage)" in rname:
            mtype = "Advantage_Pentagon"
        elif "Award" in rname:
            mtype = "Region_Award_Box"
        elif vr["zone"] == "Global Demand":
            mtype = "Global_Demand_Tile_Slot"
        elif vr["zone"] == "General Records Track":
            mtype = "General_Records_Overflow_Slot"
        else:
            mtype = "Other"
        missing_vassal.append(
            {
                "name": rname,
                "type": mtype,
                "region": vr["zone"].replace(" ", "_"),
                "center": {"x": vr["x"], "y": vr["y"]},
            }
        )

    return {
        "board": {
            "name": "Imperial Struggle",
            "width": board_data["board"]["width"],
            "height": board_data["board"]["height"],
            "total_spaces": len(enriched_spaces),
            "flagged_for_verification": len(flagged_spaces),
            "missing_vassal_spaces_count": len(missing_vassal),
        },
        "spaces": enriched_spaces,
        "missing_vassal_spaces": missing_vassal,
        "verification_flags": flagged_spaces,
    }


# ---------------------------------------------------------------------------
# Task 2: Extract data/tiles.json
# ---------------------------------------------------------------------------

def build_tiles_json(root: ET.Element) -> Dict[str, Any]:
    # 1. Investment Tiles (24)
    investment_tiles: List[Dict[str, Any]] = []
    # Exact verified APs for INV_14 (Vassal entryName typo says Econ 2, actual tile image Investment_14.jpg prints Econ 3)
    ap_code_map = {"Dipl": "diplomacy_ap", "Mil": "military_ap", "Econ": "economic_ap"}
    type_name_map = {"Dipl": "Diplomacy", "Mil": "Military", "Econ": "Economic"}

    for dp in root.iter("VASSAL.build.module.map.DrawPile"):
        if dp.attrib.get("name") == "Investment Tiles":
            for i, c in enumerate(dp.iter("VASSAL.build.widget.CardSlot"), 1):
                en = c.attrib.get("entryName", "")
                txt = c.text or ""
                img_m = re.search(r"(Investment_\d+\.(?:jpg|png))", txt)
                img = img_m.group(1) if img_m else ""

                # Parse "Investment Tile Dipl 4/Mil 2 [+ Event] [+ Mil Upgrade]"
                ap_m = re.search(r"(Dipl|Mil|Econ)\s+(\d+)/(Dipl|Mil|Econ)\s+(\d+)", en)
                aps = {"diplomacy_ap": 0, "military_ap": 0, "economic_ap": 0}
                major_type, minor_type = "", ""
                vassal_note = None
                if ap_m:
                    t1, v1, t2, v2 = ap_m.group(1), int(ap_m.group(2)), ap_m.group(3), int(ap_m.group(4))
                    # Fix confirmed Vassal entryName typo on Investment_14.jpg (prints Econ 3, not Econ 2)
                    if img == "Investment_14.jpg" and v1 == 2:
                        v1 = 3
                        vassal_note = (
                            "Vassal entryName reads 'Econ 2/Dipl 2 + Event', but tile artwork "
                            "Investment_14.jpg prints Economic 3 / Diplomacy 2 + Event."
                        )
                    aps[ap_code_map[t1]] = v1
                    aps[ap_code_map[t2]] = v2
                    major_type = type_name_map[t1]
                    minor_type = type_name_map[t2]

                has_event = "Event" in en
                has_mil_upgrade = "Mil Upgrade" in en
                bonus_effects: List[str] = []
                if has_event:
                    bonus_effects.append("Play Event Card")
                if has_mil_upgrade:
                    bonus_effects.append("Military Upgrade")

                clean_name = (
                    f"{major_type} {aps[major_type.lower() + '_ap']} / "
                    f"{minor_type} {aps[minor_type.lower() + '_ap']}"
                    + (" + Event" if has_event else "")
                    + (" + Military Upgrade" if has_mil_upgrade else "")
                )

                tile_obj: Dict[str, Any] = {
                    "id": f"INV_{i:02d}",
                    "name": clean_name,
                    "vassal_name": en,
                    "tile_type": "Investment",
                    "era": "All",
                    "major_action_type": major_type,
                    "minor_action_type": minor_type,
                    "diplomacy_ap": aps["diplomacy_ap"],
                    "military_ap": aps["military_ap"],
                    "economic_ap": aps["economic_ap"],
                    "major_event": has_event,
                    "allows_military_upgrade": has_mil_upgrade,
                    "bonus_effects": bonus_effects,
                    "image": img,
                }
                if vassal_note:
                    tile_obj["vassal_note"] = vassal_note
                investment_tiles.append(tile_obj)

    # 2. War Tiles (32 Basic + 96 Bonus = 128)
    war_to_era = {
        "Basic": "All",
        "WSS": "Succession",
        "WAS": "Empire",
        "7YW": "Empire",
        "AWI": "Revolution",
    }
    war_full_name = {
        "Basic": "Basic (All Wars)",
        "WSS": "War of the Spanish Succession",
        "WAS": "War of the Austrian Succession",
        "7YW": "Seven Years War",
        "AWI": "American War of Independence",
    }

    war_tiles: List[Dict[str, Any]] = []
    counters: Dict[str, int] = {}

    for parent in root.iter():
        for child in list(parent):
            if child.tag not in ("VASSAL.build.widget.CardSlot", "VASSAL.build.widget.PieceSlot"):
                continue
            txt = child.text or ""
            en = child.attrib.get("entryName", "")
            img_m = re.search(r"(WarTile_[^;,]+\.(?:png|jpg))", txt)
            if not img_m:
                continue
            img = img_m.group(1)

            # Parse WarScore from state part
            piece_idx = txt.find("piece;")
            score_val = 0
            if piece_idx != -1:
                sm = re.search(r"(?<!\\)/([^\\\t]+)", txt[piece_idx:])
                if sm:
                    try:
                        score_val = int(sm.group(1))
                    except ValueError:
                        score_val = 0

            faction = "Britain" if ("_BR-" in img or "British" in en) else "France"
            is_basic = "Basic" in img
            if is_basic:
                war_code = "Basic"
                tile_class = "Basic"
                # Parse exact bonus effect from Basic War Tile filename/entryName
                if "Unflag" in img:
                    eff = [f"Opponent unflags 1 Political or Market space in theater"]
                elif "FortFleet" in img:
                    eff = ["Damage opponent Fort or return opponent Squadron to Navy Box"]
                elif "Debt" in img:
                    eff = ["Opponent takes +1 Debt"]
                else:
                    eff = []
                # Clean name
                name = en
            else:
                tile_class = "Bonus"
                wm = re.search(r"WarTile_(WSS|WAS|7YW|AWI)_", img)
                war_code = wm.group(1) if wm else "Unknown"
                # Extract quoted tile title if present
                qm = re.search(r'"([^"]+)"', en)
                short_name = qm.group(1) if qm else en
                # Fix minor Vassal typo "de Coignyy" -> "de Coigny", "de Villiars" -> "de Villars"
                short_name = short_name.replace("de Coignyy", "de Coigny").replace("de Villiars", "de Villars")
                name = short_name
                eff_code = BONUS_WAR_TILE_EFFECTS.get(img, "none")
                if eff_code == "damage_fort_or_return_squadron":
                    eff = ["Damage opponent Fort or return opponent Squadron to Navy Box"]
                elif eff_code == "opponent_debt_1":
                    eff = ["Opponent takes +1 Debt"]
                else:
                    eff = []

            prefix = f"WT_{war_code.upper()}_{'BR' if faction == 'Britain' else 'FR'}"
            counters[prefix] = counters.get(prefix, 0) + 1
            tid = f"{prefix}_{counters[prefix]:02d}"

            war_tiles.append(
                {
                    "id": tid,
                    "name": name,
                    "vassal_name": en,
                    "tile_type": "War",
                    "tile_class": tile_class,
                    "faction": faction,
                    "era": war_to_era.get(war_code, "Unknown"),
                    "war_code": war_code,
                    "war_name": war_full_name.get(war_code, war_code),
                    "strength": score_val,
                    "diplomacy_ap": 0,
                    "military_ap": 0,
                    "economic_ap": 0,
                    "major_event": False,
                    "bonus_effects": eff,
                    "image": img,
                }
            )

    # Sort War Tiles cleanly by war order, faction, and ID
    war_order = {"Basic": 0, "WSS": 1, "WAS": 2, "7YW": 3, "AWI": 4}
    war_tiles.sort(key=lambda t: (war_order.get(t["war_code"], 9), t["faction"], t["id"]))

    return {
        "summary": {
            "total_tiles": len(investment_tiles) + len(war_tiles),
            "investment_tiles": len(investment_tiles),
            "war_tiles": len(war_tiles),
            "war_tiles_basic": sum(1 for t in war_tiles if t["tile_class"] == "Basic"),
            "war_tiles_bonus": sum(1 for t in war_tiles if t["tile_class"] == "Bonus"),
        },
        "investment_tiles": investment_tiles,
        "war_tiles": war_tiles,
    }


# ---------------------------------------------------------------------------
# Task 3: Extract data/cards.json
# ---------------------------------------------------------------------------

def build_cards_json(root: ET.Element) -> Dict[str, Any]:
    protos = {p.attrib.get("name", ""): (p.text or "") for p in root.iter("VASSAL.build.module.PrototypeDefinition")}

    # 1. Event Cards (41)
    event_cards: List[Dict[str, Any]] = []
    for dp_name, era in [("Event Cards", "Succession"), ("Empire", "Empire"), ("Revolution", "Revolution")]:
        for dp in root.iter("VASSAL.build.module.map.DrawPile"):
            if dp.attrib.get("name") == dp_name:
                for c in dp.iter("VASSAL.build.widget.CardSlot"):
                    en = c.attrib.get("entryName", "")
                    num = int(en[:2])
                    title = en[3:].strip()
                    # Normalize Vassal minor typo "War of Jenkin's Ear" -> "War of Jenkins' Ear"
                    if num == 5:
                        title = "War of Jenkins' Ear"
                    pt = protos.get(en, "")
                    img_m = re.search(r"(Card-[^;,]+\.(?:png|jpg))", pt)
                    img = img_m.group(1) if img_m else ""

                    meta = EVENT_CARD_TEXT[num]
                    if meta["faction"] == "Both":
                        full_text = f"Britain — {meta['britain_text']} | France — {meta['france_text']}"
                    else:
                        full_text = meta["rules_text"]

                    card_obj: Dict[str, Any] = {
                        "id": f"EV_{num:02d}",
                        "card_number": num,
                        "title": title,
                        "card_type": "Event",
                        "era": era,
                        "faction": meta["faction"],
                        "tile_match_icon": meta["tile_match_icon"],
                        "bonus_condition": meta["bonus_condition"],
                        "rules_text": full_text,
                        "remove_after_play": True,
                        "image": img,
                    }
                    if meta["faction"] == "Both":
                        card_obj["britain_effect"] = meta["britain_text"]
                        card_obj["france_effect"] = meta["france_text"]
                    event_cards.append(card_obj)

    event_cards.sort(key=lambda c: c["card_number"])

    # 2. Ministry Cards (26)
    ministry_cards: List[Dict[str, Any]] = []
    for s in root.iter("VASSAL.build.module.map.SetupStack"):
        b = s.attrib.get("owningBoard", "")
        if "Ministry" not in b:
            continue
        y = int(s.attrib.get("y", 0))
        primary_era = "Succession" if y < 500 else ("Empire" if y < 1000 else "Revolution")
        faction = "Britain" if "British" in b else "France"
        for p in s.iter("VASSAL.build.widget.PieceSlot"):
            title = p.attrib.get("entryName", "")
            pt = protos.get(title, "")
            img_m = re.search(r"([^;,]*(?:Ministry)[^;,]+\.(?:png|jpg))", pt)
            img = img_m.group(1) if img_m else ""

            meta = MINISTRY_CARD_META[title]
            card_obj = {
                "id": meta["card_id"],
                "title": title,
                "card_type": "Ministry",
                "era": primary_era,
                "available_eras": meta["available_eras"],
                "faction": faction,
                "keywords": meta["keywords"],
                "rules_text": meta["rules_text"],
                "remove_after_play": meta["remove_after_play"],
                "image": img,
            }
            if "conditional_removal" in meta:
                card_obj["conditional_removal"] = meta["conditional_removal"]
            ministry_cards.append(card_obj)

    ministry_cards.sort(key=lambda c: int(c["id"].split("-")[1]))

    return {
        "summary": {
            "total_cards": len(event_cards) + len(ministry_cards),
            "event_cards": len(event_cards),
            "event_cards_by_era": {
                "Succession": sum(1 for c in event_cards if c["era"] == "Succession"),
                "Empire": sum(1 for c in event_cards if c["era"] == "Empire"),
                "Revolution": sum(1 for c in event_cards if c["era"] == "Revolution"),
            },
            "ministry_cards": len(ministry_cards),
            "ministry_cards_by_faction": {
                "Britain": sum(1 for c in ministry_cards if c["faction"] == "Britain"),
                "France": sum(1 for c in ministry_cards if c["faction"] == "France"),
            },
        },
        "event_cards": event_cards,
        "ministry_cards": ministry_cards,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract Imperial Struggle JSON data from Vassal buildFile.xml.")
    parser.add_argument("--build-file", required=True, help="Path to Vassal buildFile.xml")
    parser.add_argument("--board-spaces", required=True, help="Path to data/board_spaces.json")
    parser.add_argument("--output-dir", required=True, help="Directory to write spaces.json, tiles.json, cards.json")
    args = parser.parse_args()

    os.makedirs(args.output_dir, exist_ok=True)
    tree = ET.parse(args.build_file)
    root = tree.getroot()

    with open(args.board_spaces, encoding="utf-8") as f:
        board_data = json.load(f)

    spaces_payload = build_spaces_json(root, board_data)
    tiles_payload = build_tiles_json(root)
    cards_payload = build_cards_json(root)

    with open(os.path.join(args.output_dir, "spaces.json"), "w", encoding="utf-8") as f:
        json.dump(spaces_payload, f, indent=2, ensure_ascii=False)
    with open(os.path.join(args.output_dir, "tiles.json"), "w", encoding="utf-8") as f:
        json.dump(tiles_payload, f, indent=2, ensure_ascii=False)
    with open(os.path.join(args.output_dir, "cards.json"), "w", encoding="utf-8") as f:
        json.dump(cards_payload, f, indent=2, ensure_ascii=False)

    print("=== EXTRACTION SUMMARY ===")
    print(f"spaces.json : {spaces_payload['board']['total_spaces']} enriched spaces "
          f"({spaces_payload['board']['flagged_for_verification']} flagged for verification, "
          f"{spaces_payload['board']['missing_vassal_spaces_count']} extra Vassal spaces cataloged)")
    print(f"tiles.json  : {tiles_payload['summary']['total_tiles']} tiles "
          f"({tiles_payload['summary']['investment_tiles']} Investment + "
          f"{tiles_payload['summary']['war_tiles']} War [{tiles_payload['summary']['war_tiles_basic']} Basic, "
          f"{tiles_payload['summary']['war_tiles_bonus']} Bonus])")
    print(f"cards.json  : {cards_payload['summary']['total_cards']} cards "
          f"({cards_payload['summary']['event_cards']} Event + {cards_payload['summary']['ministry_cards']} Ministry)")


if __name__ == "__main__":
    main()
