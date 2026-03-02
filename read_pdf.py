import sys
import pypdf

def extract_pdf(pdf_path):
    try:
        with open(pdf_path, 'rb') as f:
            reader = pypdf.PdfReader(f)
            text = ""
            for i in range(len(reader.pages)):
                text += reader.pages[i].extract_text() + "\n"
            return text
    except Exception as e:
        return f"failed: {e}"

if __name__ == "__main__":
    text = extract_pdf(sys.argv[1])
    with open("e:/Physics-trader/pdf_content.txt", "w", encoding="utf-8") as f:
        f.write(text)
    print("Done")
