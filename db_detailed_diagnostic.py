import sqlite3
import os

db_path = r"researcher\data\allianz_research_v2.db"
if not os.path.exists(db_path):
    print(f"❌ Database not found at {db_path}")
    exit()

try:
    conn = sqlite3.connect(db_path)
    cursor = conn.cursor()
    
    print("--- L2 Book Counts ---")
    cursor.execute("SELECT symbol, COUNT(*) FROM l2_book_deep GROUP BY symbol ORDER BY COUNT(*) DESC")
    l2_rows = cursor.fetchall()
    for symbol, count in l2_rows:
        print(f"{symbol}: {count}")
    
    print("\n--- Trade Counts ---")
    cursor.execute("SELECT symbol, COUNT(*) FROM trades_raw GROUP BY symbol ORDER BY COUNT(*) DESC")
    tr_rows = cursor.fetchall()
    for symbol, count in tr_rows:
        print(f"{symbol}: {count}")
        
    print("\n--- Profile Counts ---")
    cursor.execute("SELECT symbol FROM profiles")
    profiles = cursor.fetchall()
    print(f"Profiles in DB: {len(profiles)}")
    print([p[0] for p in profiles])

    conn.close()
except Exception as e:
    print(f"❌ Error: {e}")
