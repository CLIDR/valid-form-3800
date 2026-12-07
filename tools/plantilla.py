"""Genera assets/plantilla_clientes.xlsx (la incluye el binario). Uso: python tools/plantilla.py"""
from openpyxl import Workbook
from openpyxl.styles import Alignment, Font, PatternFill
from openpyxl.worksheet.datavalidation import DataValidation

wb = Workbook()
ws = wb.active
ws.title = "Clientes"
cab = ["ruc", "razon_social", "usuario_sol", "clave_sol"]
ancho = [16, 48, 16, 18]
ws.append(cab)
for i, (c, w) in enumerate(zip(cab, ancho), start=1):
    celda = ws.cell(row=1, column=i)
    celda.font = Font(bold=True, color="FFFFFF")
    celda.fill = PatternFill("solid", fgColor="1F4E79")
    celda.alignment = Alignment(horizontal="center")
    ws.column_dimensions[celda.column_letter].width = w
# Texto: Excel no convierte el RUC a número ni quita ceros de la clave.
for col in "ABCD":
    for fila in range(2, 2001):
        ws[f"{col}{fila}"].number_format = "@"
ws.freeze_panes = "A2"

def regla(formula, rango, titulo, msg):
    dv = DataValidation(type="custom", formula1=formula, allow_blank=True, showErrorMessage=True, errorTitle=titulo, error=msg)
    ws.add_data_validation(dv)
    dv.add(rango)

regla("AND(LEN(A2)=11,ISNUMBER(--A2))", "A2:A2000", "RUC inválido", "El RUC debe tener 11 dígitos.")
regla("LEN(C2)=8", "C2:C2000", "Usuario SOL inválido", "El usuario SOL tiene 8 caracteres.")
regla("LEN(D2)>=6", "D2:D2000", "Clave SOL inválida", "La clave SOL tiene al menos 6 caracteres.")

ins = wb.create_sheet("Instrucciones")
ins.column_dimensions["A"].width = 110
for linea in [
    "Plantilla de clientes · valid-form-3800 (consulta FV3800 Beneficiario Final)",
    "",
    "1. Llene la hoja 'Clientes': una fila por RUC, sin cambiar ni mover los encabezados.",
    "2. ruc: 11 dígitos.  razon_social: nombre del contribuyente.",
    "3. usuario_sol: usuario SOL de 8 caracteres.  clave_sol: clave SOL vigente.",
    "4. Si el RUC ya existe en la aplicación, se actualizan su razón social, usuario y clave.",
    "5. Guarde el archivo e impórtelo desde 'Importar Excel'. Las filas con error se muestran antes de importar.",
    "",
    "El archivo contiene claves SOL: bórrelo o guárdelo en un lugar seguro después de importarlo.",
]:
    ins.append([linea])
ins["A1"].font = Font(bold=True, size=13)
ins["A9"].font = Font(bold=True, color="C00000")

wb.save("assets/plantilla_clientes.xlsx")
print("ok")
