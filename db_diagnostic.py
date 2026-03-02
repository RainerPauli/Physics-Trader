import sqlite3
import os

db_path = r"researcher\data\allianz_research_v2.db"
if not os.path.exists(db_path):
    print(f"❌ Database not found at {db_path}")
    exit()

try:
    conn = sqlite3.connect(db_path)
    cursor = conn.cursor()
    
    cursor.execute("SELECT COUNT(*) FROM profiles")
    count = cursor.fetchone()[0]
    print(f"📊 Profiles in DB: {count}")
    
    cursor.execute("SELECT COUNT(*) FROM l2_book_deep")
    l2_count = cursor.fetchone()[0]
    print(f"📊 L2 Ticks in DB: {l2_count}")
    
    cursor.execute("SELECT COUNT(*) FROM trades_raw")
    tr_count = cursor.fetchone()[0]
    print(f"📊 Trades in DB: {tr_count}")
    
    if count > 0:
        cursor.execute("SELECT symbol FROM profiles LIMIT 10")
        symbols = [row[0] for row in cursor.fetchall()]
        print(f"💎 Sample Symbols: {symbols}")
        
    conn.close()
except Exception as e:
    print(f"❌ Error: {e}")
