# Descubrimiento SUNAT (dic-2026)

## Por qué no el token del gestor SIRE de starsoft-rea
`starsoft-rea/apps/api/src/sire/sunat.client.ts` pide el token en
`api-seguridad.sunat.gob.pe/v1/clientessol/{client_id}/oauth2/token/` (grant `password`, usuario = RUC + usuario SOL).
Exige client_id y client_secret (credenciales API generadas en SOL) y la API SIRE no consulta el FV3800.
De starsoft se copian el patrón de reintentos, los mensajes de error y el cifrado AES-256-GCM de la clave.

## Login del Menú SOL por HTTP (sin navegador)
1. `GET https://e-menu.sunat.gob.pe/cl-ti-itmenu/MenuInternet.htm` → HTML con `redirect("https://api-seguridad.sunat.gob.pe/v1/clientessol/4f3b88b3-d9d6-402a-b85d-6a0bc857746a/oauth2/authen?redirect_uri=...&state=...&client_id=...&response_type=code")`.
   Sin User-Agent de navegador SUNAT corta la conexión, y su firewall responde "Request Rejected" si todos los
   encabezados van en minúscula (ureq/http): se usa reqwest con `http1_title_case_headers()`.
2. `GET` esa URL → redirige a `.../oauth2/loginMenuSol?lang=es-PE&showDni=true&showLanguages=false&originalUrl=https://e-menu.sunat.gob.pe/cl-ti-itmenu/AutenticaMenuInternet.htm&state=...`.
3. `POST .../oauth2/j_security_check` (form `LoginForm`), campos:
   `tipo=2` (RUC; 1 = DNI), `dni=`, `custom_ruc=<RUC>`, `j_username=<usuario SOL>`, `j_password=<clave>`, `captcha=`,
   `originalUrl`, `lang`, `state` (los tres copiados de la query por `url2Fields`: `split('=')[1]` + `unescape`, por eso el `state` pierde el `=` final).
4. Captcha: `AutenticaMenuInternetPlataforma.htm` (action=fails) lo activa con 3 o más fallos → la app no reintenta el login.
5. Validaciones del formulario: RUC 11 dígitos con dígito verificador (`valruc`), usuario de 8 caracteres, clave de 6 o más.

## Consulta del FV3800
Menú SOL → Mis declaraciones informativas → Informativas → **Consulta de Declaraciones Informativas** (opción `12.2.1.1.27`).
1. Abrir la opción crea la sesión de la aplicación en ww1: `GET https://e-menu.sunat.gob.pe/cl-ti-itmenu/MenuInternet.htm?action=execute&code=12.2.1.1.27&s=ww1`
   (es lo que carga el iframe `iframeApplication` vía `ejecuta()` → `logoutAndLoad2()`).
2. `GET https://ww1.sunat.gob.pe/ol-ti-itanalisis-consulta/ConsultaDeclaracionInformativa?idRequerimiento=&tipoDeclaracion=3&subtipoDeclaracion=FV3800&periodo=&_=<ms>`
   (`tipoDeclaracion=3` = Formulario Virtual; `periodo` vacío = todos, o `aaaa` / `aaaa/mm`).
3. Respuesta JSON:
   - presentado: `estadoRespuesta: 1`, `datos[]` con `numeroOrden`, `periodoInformacionDeclarada.formated`, `estadoActual`, `fechaEstadoActual`,
     `recursosAsociados[0].fechaGeneracionRecurso` (fecha de la constancia) — ver `tests/fixtures/fv3800_presentado.json` (RUC anonimizado).
   - no presentado: `estadoRespuesta: 0`, `mensaje.mensaje = "No existen declaraciones informativas para los datos consultados."`, `datos: null`.
4. Constancia PDF (botón "Descargar PDF"): `GET https://ww1.sunat.gob.pe/cl-at-framework-unloadfile/descargaArchivoAlias?data0_sis_id=1000&data0_num_id=<recursosAsociados[0].codigoIdentificacionRecurso>`
   → `application/pdf`. La app la guarda en `%APPDATA%\valid-form-3800\constancias\<RUC>.pdf` y la muestra con hayro (`src/visor.rs`).
