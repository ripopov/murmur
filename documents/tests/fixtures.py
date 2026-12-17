# /// script
# dependencies = ["reportlab", "python-docx", "python-pptx", "openpyxl"]
# ///
"""Regenerate the small, synthetic documents used by Rust and X11 tests with uv run."""
from pathlib import Path
from reportlab.pdfgen.canvas import Canvas
from reportlab.lib.colors import HexColor
from docx import Document
from pptx import Presentation
from pptx.dml.color import RGBColor
from pptx.util import Inches, Pt
from openpyxl import Workbook

root = Path(__file__).parent / 'data'
root.mkdir(exist_ok=True)
pdf = Canvas(str(root/'Review.pdf'), pagesize=(540,700), invariant=True)
pdf.setAuthor("Murmur tests")
pdf.setTitle("Orbit Studio design review")
themes = ["Design review","Goals","Research","Findings","Typography","Colors","Layout","Review","Schedule","Decisions"]
for number, title in enumerate(themes,1):
    pdf.setFillColor(HexColor("#15354a" if number%2 else "#125952"))
    pdf.rect(0,420,540,280,fill=True,stroke=False)
    pdf.setFillColor(HexColor("#79e1c4"))
    pdf.setFont("Helvetica-Bold",13)
    pdf.drawString(42,650,"ORBIT STUDIO   /   PRODUCT")
    pdf.setFont("Helvetica",15)
    pdf.drawRightString(498,650,f"{number:02}   /   10")
    pdf.setFillColor(HexColor("#ffffff"))
    pdf.setFont("Helvetica-Bold",42)
    pdf.drawString(42,499,title)
    pdf.setFont("Helvetica",16)
    pdf.drawString(43,459,"Desktop workspace  /  Quarterly planning")
    pdf.setFillColor(HexColor("#15354a"))
    pdf.setFont("Helvetica-Bold",22)
    pdf.drawString(42,360,"What we learned")
    pdf.setFont("Helvetica",14)
    pdf.drawString(42,328,"Teams return to the same conversations throughout the day.")
    pdf.drawString(42,306,"Their work should be easy to find, even after a restart.")
    for i, (metric, value) in enumerate([("Find unread",71),("Recover draft",83),("Switch teams",95)]):
        y=248-i*52
        pdf.setFillColor(HexColor("#15354a"))
        pdf.drawString(42,y,metric)
        pdf.drawRightString(498,y,f"{value}%")
        pdf.setFillColor(HexColor("#daebe6"))
        pdf.roundRect(175,y-2,260,14,6,fill=True,stroke=False)
        pdf.setFillColor(HexColor("#177e6a"))
        pdf.roundRect(175,y-2,2.6*value,14,6,fill=True,stroke=False)
    pdf.setFont("Helvetica",11)
    pdf.setFillColor(HexColor("#4f6877"))
    pdf.drawString(42,48,"Sample data for preview testing")
    pdf.showPage()
pdf.save()

word=Document()
word.core_properties.author="Murmur tests"
word.add_heading("Launch checklist",0)
word.add_paragraph("Release coordinator: Jamie Reed")
word.add_paragraph("Confirm that text remains readable at 125% zoom.")
word.add_heading("Sign-off",1)
tbl=word.add_table(rows=2,cols=2)
for i,(team,reviewer) in enumerate([("Product","Alex Hart"),("Engineering","Mila Park")]):
    tbl.cell(i,0).text=team
    tbl.cell(i,1).text=reviewer
word.add_paragraph("Привет! Café, resumé, and こんにちは.")
word.save(root/'Launch.docx')

book=Workbook()
book.active.title="Launch"
book.active.append(["Team","Owner","Progress"])
book.active.append(["Design","Jamie Reed",98])
book.active.append(["Engineering","Mila Park",74])
sheet=book.create_sheet("Budget")
sheet.append(["Expense","Cost"])
sheet.append(["Licences",246])
sheet.append(["Workspace",610])
book.save(root/'Plan.xlsx')

slides=Presentation()
slides.core_properties.author="Murmur tests"
for i,text in enumerate(["Launch review","Next steps"]):
    slide=slides.slides.add_slide(slides.slide_layouts[6])
    slide.background.fill.solid()
    slide.background.fill.fore_color.rgb=RGBColor(0x15,0x35+22*i,0x4a)
    for y,pt,content in [(1.2,18,"ORBIT STUDIO"),(2.4,46,text),(4,24,["Product design","Friday at 10:30"][i])]:
        frame=slide.shapes.add_textbox(Inches(1), Inches(y), Inches(8), Inches(1)).text_frame
        frame.text=content
        paragraph=frame.paragraphs[0]
        paragraph.font.size=Pt(pt)
        paragraph.font.name="Arial"
        paragraph.font.color.rgb=RGBColor(220,255,247)
slides.save(root/'Update.pptx')
