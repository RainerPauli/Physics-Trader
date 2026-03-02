import sqlite3
import os

db_path = r"researcher\data\allianz_research_v2.db"
if not os.path.exists(db_path):
    print(f"❌ Database not found at {db_path}")
    exit()

try:
    conn = sqlite3.connect(db_path)
    cursor = conn.cursor()
    
    # 1. Alle Profile in der DB
    cursor.execute("SELECT symbol FROM profiles")
    profile_symbols = {p[0] for p in cursor.fetchall()}
    print(f"Total Profiles in DB Table: {len(profile_symbols)}")

    # 2. Alle Symbole in l2_book_deep
    cursor.execute("SELECT symbol, COUNT(*) FROM l2_book_deep GROUP BY symbol")
    l2_counts = {row[0]: row[1] for row in cursor.fetchall()}
    
    # 3. Alle Symbole in trades_raw
    cursor.execute("SELECT symbol, COUNT(*) FROM trades_raw GROUP BY symbol")
    tr_counts = {row[0]: row[1] for row in cursor.fetchall()}

    # Vergleich
    print("\n--- Assets with Profils but potentially missing Data ---")
    missing_l2 = []
    low_l2 = []
    for s in sorted(profile_symbols):
        cnt = l2_counts.get(s, 0)
        if cnt == 0:
            missing_l2.append(s)
        elif cnt < 500:
            low_l2.append(f"{s}({cnt})")
            
    print(f"Missing L2 Data: {len(missing_l2)}")
    print(missing_l2[:20], "..." if len(missing_l2) > 20 else "")
    
    print(f"\nLow L2 Data (<500): {len(low_l2)}")
    print(low_l2[:20], "..." if len(low_l2) > 20 else "")

    print("\nTotal Symbols in L2 Table:", len(l2_counts))
    print("Total Symbols in Trade Table:", len(tr_counts))

    conn.close()
except Exception as e:
    print(f"❌ Error: {e}")
