# Supermarket POS (SPOS)

![Version](https://img.shields.io/badge/version-0.1.0--alpha-orange) ![Rust](https://img.shields.io/badge/Rust-2021-000000) ![Tauri](https://img.shields.io/badge/Tauri-v2-24C8DB) ![SQLite](https://img.shields.io/badge/SQLite-WAL-003B57) ![Local First](https://img.shields.io/badge/architecture-local--first-198754)

Sistema de escritorio para ventas, control de caja, inventario y Kardex de supermercados y pequeños comercios. Desarrollado con Rust, Tauri, React y SQLite, con una arquitectura **Local-First** que permite registrar operaciones localmente sin depender de una conexión permanente a Internet.

> **Estado: v0.1.0 Alpha.** Arranque, configuración inicial e inicio de sesión comprobados en macOS Monterey Intel. Compilación cruzada para Windows x64 confirmada por el desarrollador desde macOS. La instalación y ejecución en Windows, las demás arquitecturas y la validación comercial integral siguen pendientes. No utilizar esta versión para operaciones fiscales o comerciales reales.

## Contenido

- [Características](#características)
- [Arquitectura](#arquitectura)
- [Compatibilidad](#compatibilidad)
- [Instalación para desarrollo](#instalación-para-desarrollo)
- [Compilación de versiones Release](#compilación-de-versiones-release)
- [Compilación de Windows desde macOS sin Homebrew](#compilación-de-windows-desde-macos-sin-homebrew)
- [Primera ejecución](#primera-ejecución)
- [Persistencia, seguridad y sincronización](#persistencia-seguridad-y-sincronización)
- [Pruebas](#pruebas)
- [Solución de problemas](#solución-de-problemas)
- [Hoja de ruta](#hoja-de-ruta)

## Características

| Módulo | Alcance actual |
|---|---|
| Punto de venta | Búsqueda por SKU/código, catálogo, carrito y cálculo de totales |
| Pagos | Efectivo, tarjeta y transferencia; pagos mixtos y cambio |
| Caja | Apertura con fondo inicial, cierre y diferencias de efectivo |
| Inventario | Alta básica de productos, entradas de existencias, lotes y vencimientos |
| Kardex | Movimientos inmutables, saldos históricos, despacho FIFO y costo promedio ponderado |
| Facturación | Comprobante local, numeración e idempotencia de solicitudes; serie DEMO no fiscal |
| Seguridad | Configuración inicial, autenticación Argon2id, RBAC y auditoría de descuentos autorizados |
| Sincronización | Outbox persistente, reintentos y recuperación de leases |
| Respaldos | Snapshot SQLite, compresión Zstandard, SHA-256 y restauración a un archivo nuevo |
| Hardware | Librería ESC/POS, gavetas, códigos GTIN, etiquetas pesables, serial y USB; diagnóstico serial desde la UI |
| Interfaz | React/TypeScript, modo claro/oscuro y atajos de teclado |

Las funciones están presentes en el código, pero no todas han superado pruebas integrales de ejecución. La administración completa de usuarios, compras, devoluciones, PDF y el control de periféricos desde la interfaz siguen pendientes.

## Arquitectura

```mermaid
flowchart TD
    UI[React + TypeScript] --> IPC[Tauri v2 / IPC]
    IPC --> DB[pos-db]
    DB --> CORE[pos-core]
    DB --> SQLITE[(SQLite WAL)]
    IPC --> HW[pos-hardware]
    IPC --> SYNC[pos-sync]
    SYNC --> SQLITE
    SYNC --> API[Servidor HTTPS opcional]
    SYNC --> BACKUP[Respaldos Zstandard]
    BILL[pos-billing / reservado]
```

| Tecnología | Responsabilidad |
|---|---|
| Rust 2021 | Dominio, persistencia y servicios nativos |
| Tauri 2.2.5 | Ventana de escritorio e IPC |
| React 18.3.1 / TypeScript 5.7.3 / Vite 6.1.0 | Frontend |
| rusqlite 0.32.1 + r2d2 | SQLite embebido y pool de conexiones |
| rust_decimal 1.36.0 / BigInt | Precisión en backend y cálculos de presentación |
| Tokio / Reqwest + Rustls | Workers y comunicaciones HTTPS |
| Argon2id | Almacenamiento de credenciales |
| serialport / rusb | Comunicación con periféricos |
| directories / zstd / sha2 | Rutas del sistema y respaldos |

### Estructura del repositorio

```text
.
├── Cargo.toml
├── Cargo.lock                 # conservar el lockfile corregido
├── package.json
├── package-lock.json          # conservar el lockfile de npm
├── README.md
├── COMPILAR.md
├── pos-core/                  # dominio y aritmética decimal
├── pos-db/                    # persistencia, migraciones y transacciones
│   ├── migrations/
│   │   ├── 001_initial_schema.sql
│   │   ├── 002_sale_requests.sql
│   │   └── connection_pragmas.sql
│   ├── src/
│   └── tests/
├── pos-hardware/              # protocolos y transportes físicos
├── pos-billing/               # reservado para facturación/PDF
├── pos-sync/                  # Outbox, respaldos y restauración
├── src-tauri/                 # aplicación nativa, IPC y configuración
│   ├── capabilities/
│   ├── icons/
│   ├── src/
│   └── tauri.conf.json
├── frontend/                  # interfaz React y pruebas JS
└── tests/                     # pruebas SQLite
```

Los lockfiles deben copiarse desde la instalación local que compiló correctamente; el ZIP original no los incluía.

## Compatibilidad

| Plataforma | Target | Estado |
|---|---|---|
| macOS 12 Monterey Intel | `x86_64-apple-darwin` | Arranque e inicio de sesión verificados |
| macOS 12+ Apple Silicon | `aarch64-apple-darwin` | Objetivo, pendiente de validar |
| macOS Universal | `universal-apple-darwin` | Objetivo, pendiente de validar |
| Windows 10/11 x64 | `x86_64-pc-windows-msvc` | Compilación cruzada confirmada; ejecución pendiente |
| Windows 10/11 ARM64 | `aarch64-pc-windows-msvc` | Objetivo, pendiente de validar |

Tauri emplea WKWebView en macOS y WebView2 en Windows. El proyecto configura macOS 12 como mínimo y el instalador offline de WebView2 en Windows. La compatibilidad efectiva de cada distribución requiere pruebas en equipos reales.

## Instalación para desarrollo

Ejecutar los comandos desde la raíz del proyecto, donde se encuentran `Cargo.toml` y `package.json`.

### macOS

Requisitos: Xcode Command Line Tools o Xcode con SDK compatible, Rust/Cargo y Node.js con npm (rama 22 compatible con el sistema). No se requiere Homebrew para el desarrollo nativo.

```bash
xcode-select -p
rustc --version
cargo --version
node --version
npm --version
```

Si faltan las herramientas de Apple: `xcode-select --install`. Instalar Rust desde [rustup.rs](https://rustup.rs/) y Node.js desde [nodejs.org](https://nodejs.org/).

```bash
export MACOSX_DEPLOYMENT_TARGET=12.0
npm ci
cargo check --workspace --locked
npm run dev
```

### Windows

Instalar Visual Studio Build Tools con desarrollo de escritorio C++, MSVC y Windows SDK, [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), Rust con toolchain MSVC y Node.js. En PowerShell:

```powershell
npm.cmd ci
cargo check --workspace --locked
npm.cmd run dev
```

Si aún no existe `package-lock.json`, usar `npm install` (en Windows `npm.cmd install`) una sola vez. Si falta `Cargo.lock`, seguir la sección de solución de problemas antes de iniciar el proyecto. No regenerar los lockfiles de una instalación funcional.

## Compilación de versiones Release

### macOS Intel

```bash
export MACOSX_DEPLOYMENT_TARGET=12.0
rustup target add x86_64-apple-darwin
npm run build -- --target x86_64-apple-darwin
```

### macOS Apple Silicon

```bash
export MACOSX_DEPLOYMENT_TARGET=12.0
rustup target add aarch64-apple-darwin
npm run build -- --target aarch64-apple-darwin
```

### macOS Universal

```bash
export MACOSX_DEPLOYMENT_TARGET=12.0
rustup target add x86_64-apple-darwin aarch64-apple-darwin
npm run build -- --target universal-apple-darwin
```

### Windows x64 (desde Windows)

```powershell
rustup target add x86_64-pc-windows-msvc
npm.cmd run build -- --target x86_64-pc-windows-msvc --bundles nsis,msi
```

### Windows ARM64 (desde Windows)

Requiere componentes MSVC ARM64.

```powershell
rustup target add aarch64-pc-windows-msvc
npm.cmd run build -- --target aarch64-pc-windows-msvc --bundles nsis
```

### Ubicación de artefactos

| Plataforma | Directorio esperado |
|---|---|
| Intel macOS | `target/x86_64-apple-darwin/release/bundle/` |
| ARM macOS | `target/aarch64-apple-darwin/release/bundle/` |
| Universal macOS | `target/universal-apple-darwin/release/bundle/` |
| Windows x64 | `target/x86_64-pc-windows-msvc/release/bundle/` |
| Windows ARM64 | `target/aarch64-pc-windows-msvc/release/bundle/` |

El empaquetado puede generar APP/DMG o NSIS/MSI según el sistema anfitrión y la configuración. Los comandos de build no sustituyen la comprobación de los archivos generados. La firma y notarización de macOS y la firma de Windows quedan pendientes.

## Compilación de Windows desde macOS sin Homebrew

Procedimiento utilizado con éxito para Windows x64 en un Mac Intel con Monterey. Requiere [MacPorts](https://www.macports.org/install.php), LLVM/Clang/LLD 18, NSIS y cargo-xwin. Instalar el paquete MacPorts correspondiente a la versión del sistema antes de ejecutar:

```bash
sudo port selfupdate
sudo port install llvm-18 clang-18 lld-18 nsis
export PATH="/opt/local/libexec/llvm-18/bin:/opt/local/bin:/opt/local/sbin:$PATH"
rehash
cargo install cargo-xwin --version 0.24.2 --locked
rustup target add x86_64-pc-windows-msvc
```

Para conservar el PATH en Zsh, ejecutar una sola vez:

```bash
echo 'export PATH="/opt/local/libexec/llvm-18/bin:/opt/local/bin:/opt/local/sbin:$PATH"' >> ~/.zshrc
source ~/.zshrc
```

Versiones comprobadas en el equipo de desarrollo:

| Herramienta | Versión |
|---|---|
| LLVM / Clang / LLD | 18.1.8 |
| NSIS | 3.12 |
| cargo-xwin | 0.24.2 |

```bash
clang --version
lld-link --version
makensis -VERSION
cargo xwin --version
```

### Windows x64: comando confirmado

```bash
npm run build -- --runner cargo-xwin --target x86_64-pc-windows-msvc
```

**No añadir `--bundles nsis` desde macOS con Tauri CLI 2.2.5:** el CLI instalado rechazó ese argumento en el anfitrión macOS. El comando anterior sin `--bundles` completó la compilación según la prueba local.

```bash
find target/x86_64-pc-windows-msvc/release -name '*.exe'
open target/x86_64-pc-windows-msvc/release/bundle/
```

Si la carpeta de bundles no existe, comprobar primero los ejecutables encontrados. Un binario `.exe` de la aplicación no es necesariamente un instalador NSIS. La prueba de instalación en Windows permanece pendiente.

### Windows ARM64: experimental

```bash
rustup target add aarch64-pc-windows-msvc
npm run build -- --runner cargo-xwin --target aarch64-pc-windows-msvc
```

El MSI debe generarse preferiblemente en Windows. GitHub Actions con un runner Windows es una alternativa para automatizar compilaciones nativas. Los usuarios finales no necesitan instalar Rust, Cargo, npm, MacPorts ni LLVM para usar los paquetes correctamente generados; pueden necesitar WebView2 o controladores del periférico correspondiente.

## Primera ejecución

1. Abrir la aplicación y crear la sucursal y la cuenta administradora. La contraseña debe tener al menos 12 caracteres; no existen credenciales predeterminadas.
2. Iniciar sesión con la cuenta creada. La configuración inicial usa COP y America/Bogota.
3. En Control de caja, crear la serie DEMO no fiscal y abrir turno con un fondo inicial de 100000 COP.
4. En Inventario, crear SKU `1001`, nombre `Arroz 1 kg`, unidad `UNIT`, precio `4000` y tasa `0`.
5. Registrar un lote `L001` con cantidad `10` y costo unitario `2500`.
6. En Punto de venta, buscar el SKU, añadir una unidad y abrir el pago con F9. Recibir `5000` en efectivo y confirmar.
7. Comprobar el Kardex y cerrar caja con el efectivo declarado.

Resultados esperados (caso ficticio): total 4000 COP, cambio 1000 COP, stock 9 y efectivo esperado 104000 COP si no hubo otras operaciones. La serie DEMO no se transmite al servidor fiscal.

| Atajo | Acción |
|---|---|
| F2 | Punto de venta y búsqueda |
| F6 | Inventario / Kardex |
| F8 | Control de caja |
| F9 | Cobrar |
| F10 | Sincronización |
| Enter | Buscar código exacto |
| Esc | Cerrar modal cuando sea seguro |
| Tab | Navegar entre controles |

En algunos Mac se necesita mantener Fn para usar las teclas de función.

## Persistencia, seguridad y sincronización

### Inventario y transacciones

SQLite utiliza WAL, `foreign_keys=ON`, `synchronous=FULL`, timeout de bloqueo de 5000 ms y tablas STRICT. El stock se deriva del Kardex, no de un campo editable del producto. Las ventas se procesan con `BEGIN IMMEDIATE` y una sola transacción que registra detalles, asignaciones FIFO, pagos, movimientos, factura interna y Outbox. Los lotes vencidos se excluyen. El identificador de solicitud permite reintentar sin duplicar ventas, siempre que se conserve el mismo identificador y contenido.

Los importes se almacenan como enteros escalados a 6 decimales, las cantidades a 3 y las tasas en partes por millón. El backend usa Decimal; la presentación usa BigInt. El precio actual se interpreta antes de impuestos. Los redondeos fiscales definitivos requieren revisión por jurisdicción.

### Seguridad y almacenamiento local

La identidad del operador se determina en el backend. RBAC contempla Cajero, Supervisor, Bodeguero y Administrador. Las contraseñas y PIN se verifican mediante Argon2; la sesión expira por inactividad a los 30 minutos. La limitación de intentos actual es volátil. Los registros de auditoría y Kardex tienen protecciones SQL, pero no son resistentes a un administrador del sistema con acceso directo al archivo. SQLite no está cifrado.

Los datos se resuelven mediante `directories::ProjectDirs` y `data_local_dir()`, en Application Support de macOS y AppData local de Windows. No están en el directorio del código fuente. No borrar los datos al actualizar ni copiar solo el archivo SQLite activo mientras existe WAL.

### Outbox y facturación

El servicio opcional se configura mediante `POS_SYNC_URL`, exclusivamente HTTPS. Sin configuración, la aplicación opera localmente. No configurar un endpoint real durante pruebas. El worker usa timeout HTTP de 30 segundos, lease de 120 segundos, backoff de hasta una hora y máximo 20 intentos. El servidor debe implementar idempotencia persistente y confirmar el identificador de la operación.

La factura JSON interna **no equivale a una factura electrónica validada por la DIAN**. La integración fiscal, firma, autenticación del proveedor y reconciliación remota están pendientes. Tampoco se garantiza consistencia global entre cajas con bases independientes desconectadas: se requiere coordinación o asignación de existencias.

### Respaldos y restauración

Al cerrar caja se encola una tarea de respaldo. El worker usa `VACUUM INTO`, verificación de integridad y claves foráneas, compresión Zstandard y checksum SHA-256. Los trabajos interrumpidos pueden recuperarse; los fallidos requieren revisión. No existe eliminación automática de copias antiguas.

Restaurar a un archivo nuevo (con la base original protegida):

```bash
cargo run -p src-tauri --bin restore -- respaldo.sqlite.zst SHA256_ESPERADO recuperada.sqlite3
```

El checksum debe sustituirse por el real. No sobrescribir una base activa; reconciliar numeración y Outbox antes de sustituir datos. El checksum no es una firma de autenticidad.

### Periféricos

La librería contempla TCP, serial y USB bulk OUT, tickets ESC/POS de 58/80 mm, pulsos de gaveta, GTIN-8/12/13/14 y etiquetas pesables. Las balanzas admiten el protocolo ASCII específico `ST,GS,+001.250,kg`, no todos los protocolos propietarios. El acceso USB depende de los drivers; no hay spooler nativo ni pruebas físicas confirmadas. La integración IPC completa de impresión, gaveta y peso todavía no está disponible. No reintentar automáticamente aperturas de gaveta ni asumir que una transmisión confirma la impresión física.

## Pruebas

```bash
npm test
npm run ui:build
python3 tests/schema_test.py
python3 tests/phase4_test.py
cargo check --workspace --locked
cargo test -p pos-core -p pos-db -p pos-hardware -p pos-sync --locked
```

Python solo se usa para pruebas de desarrollo. En Windows puede utilizarse `python` y `npm.cmd`.

Resultados registrados en el ZIP original: 4/4 pruebas JavaScript y 13/13 ejecuciones SQLite (8 casos distintos, 5 repetidos por descubrimiento). Las pruebas Rust completas no cuentan con resultado confirmado en esta documentación. El arranque y acceso administrativo en macOS Intel y la compilación cruzada Windows x64 fueron confirmados posteriormente por el desarrollador.

## Solución de problemas

### serialport 4.7.0 retirado (yanked)

Si se trabaja con el ZIP original, cambiar la dependencia en `Cargo.toml`:

```toml
serialport = { version = "=4.7.3", default-features = false }
```

### Incompatibilidad entre tauri-build y tauri-utils

La resolución original permitió `tauri-utils 2.10.4`, incompatible con las firmas usadas por `tauri-build 2.0.5`. La combinación comprobada en macOS es:

| Crate | Versión |
|---|---|
| tauri | 2.2.5 |
| tauri-build | 2.0.5 |
| tauri-utils | 2.1.1 |
| tauri-codegen | 2.0.4 |
| tauri-macros | 2.0.4 |
| tauri-runtime | 2.3.0 |
| tauri-runtime-wry | 2.3.0 |

Solo si se ha perdido el lockfile corregido, aplicar primero el cambio de serialport y ejecutar:

```bash
cargo generate-lockfile
cargo update -p tauri-macros --precise 2.0.4
cargo update -p tauri-codegen --precise 2.0.4
cargo update -p tauri-runtime-wry --precise 2.3.0
cargo update -p tauri-runtime --precise 2.3.0
cargo update -p tauri-utils --precise 2.1.1
cargo tree -p src-tauri
cargo check --workspace --locked
```

Esta secuencia recuperó la combinación en el equipo de desarrollo; futuras resoluciones pueden introducir nuevos conflictos. No editar `.cargo/registry`, no ejecutar `cargo update` sin motivo ni eliminar el lockfile funcional. Las versiones históricas no implican que estén libres de vulnerabilidades.

### Otros errores conocidos

| Mensaje | Solución |
|---|---|
| `zsh: command not found: npm.cmd` | Usar `npm` en macOS; `npm.cmd` es para Windows |
| `makensis` no encontrado | Instalar NSIS con MacPorts y revisar PATH |
| `invalid value 'nsis' for --bundles` en macOS | Omitir `--bundles` en el comando cruzado confirmado |
| Vulnerabilidades npm | Revisar `npm audit`; no aplicar `npm audit fix --force` sin evaluar incompatibilidades |

## Hoja de ruta

- [x] Workspace modular y esquema SQLite.
- [x] Dominio y motor transaccional de ventas.
- [x] Librería de hardware y protocolos.
- [x] Backend Tauri, autenticación, caja, Outbox y respaldos.
- [x] Interfaz React y primera ejecución macOS Intel.
- [x] Compilación cruzada Windows x64.
- [ ] Validar ventas, pagos, devoluciones, Kardex y Corte Z de extremo a extremo.
- [ ] Completar compras, clientes/proveedores, usuarios y permisos, anulaciones y auditoría.
- [ ] Persistir carritos y recuperar solicitudes después de reinicios.
- [ ] Completar IPC de hardware, pruebas físicas y generación PDF.
- [ ] Implementar facturación fiscal según jurisdicción.
- [ ] Validar Windows x64/ARM64, macOS Apple Silicon y Universal.
- [ ] Auditar dependencias, resolver vulnerabilidades, firmar y notarizar distribuciones.

## Autoría y licencia

**Desarrollo:** Andrés Báez.

Licencia pendiente de definición. No se concede una licencia de código abierto por el solo hecho de publicar el repositorio; establecer una licencia explícita antes de distribuirlo como tal.

---

Supermarket POS · v0.1.0 Alpha · Local-First · Rust + Tauri
