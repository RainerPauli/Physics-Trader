import sqlite3
import pandas as pd
db = r'E:\Physics-trader\researcher\data\allianz_research_v2.db'
conn = sqlite3.connect(db)
print("--- Columns of l2_book_deep ---")
df = pd.read_sql_query("PRAGMA table_info(l2_book_deep)", conn)
for name in df['name']:
    print(name)
conn.close()
