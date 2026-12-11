# Compilar Supermarket POS — Fase 5

Código fuente acumulativo. No es instalador firmado ni versión productiva certificada. Requiere conexión durante instalación de dependencias; la venta local no necesita Internet. Ejecutar comandos en la raíz (donde están Cargo.toml y package.json).

## macOS 12 Monterey o posterior (Intel / Apple Silicon)
- Xcode Command Line Tools: `xcode-select --install`. Si ya están instaladas, `xcode-select -p`.
- Instalar Rust estable mediante https://rustup.rs/ (seleccionar toolchain compatible con el sistema) y Node.js 22 compatible con macOS 12, por ejemplo desde https://nodejs.org/ (comprobar requisitos del binario elegido).
- Verificar `rustc -V`, `cargo -V`, `node -v`, `npm -v`, `uname -m`.
- `export MACOSX_DEPLOYMENT_TARGET=12.0`
- `npm install`
- `cargo generate-lockfile`
- `npm run dev` (interfaz en desarrollo + backend nativo).
- `npm run build -- --bundles app,dmg` (empaquetado release nativo).
- Intel: `rustup target add x86_64-apple-darwin`; `npm run build -- --target x86_64-apple-darwin --bundles app,dmg`.
- Apple Silicon: `rustup target add aarch64-apple-darwin`; `npm run build -- --target aarch64-apple-darwin --bundles app,dmg`.
- Universal: instalar ambos targets y usar `npm run build -- --target universal-apple-darwin --bundles app,dmg` si el SDK y la compilación de dependencias lo permiten.

## Windows 10/11
- Instalar Visual Studio 2022 Build Tools con Desarrollo para escritorio con C++, MSVC y Windows SDK; para ARM64 instalar componentes ARM64.
- Instalar WebView2 Runtime si no existe, Rust MSVC desde https://rustup.rs/ y Node.js 22 desde https://nodejs.org/.
- En PowerShell: `rustc -V`, `cargo -V`, `node -v`, `npm.cmd -v`.
- `npm.cmd install`
- `cargo generate-lockfile`
- `npm.cmd run dev`
- `npm.cmd run build -- --bundles nsis` (EXE); para MSI: `npm.cmd run build -- --bundles msi` (WiX y sus requisitos según la plataforma).
- x64: `rustup target add x86_64-pc-windows-msvc`; `npm.cmd run build -- --target x86_64-pc-windows-msvc --bundles nsis`.
- ARM64: `rustup target add aarch64-pc-windows-msvc`; `npm.cmd run build -- --target aarch64-pc-windows-msvc --bundles nsis`.

## Alternativa de diagnóstico (sin CLI de Tauri)
`npm run ui:build` seguido de `cargo run -p src-tauri`. Para binario optimizado `cargo build -p src-tauri --release`. Esto no genera instalador. Los bundles están normalmente en `target/release/bundle/` o `target/<target>/release/bundle/`.

## Pruebas
`npm test` (aritmética BigInt); `python3 tests/phase4_test.py` (SQLite, Python opcional); `cargo test -p pos-core -p pos-db -p pos-hardware -p pos-sync`; `cargo check --workspace`. Guardar Cargo.lock y package-lock.json cuando se generen y emplear npm ci / cargo --locked después.

## Primera venta de prueba (sin datos reales)
1. Crear administrador y sucursal. Contraseña de al menos 12 caracteres. Iniciar sesión.
2. Control de caja: crear serie DEMO (no fiscal, no transmitida) y abrir turno con fondo inicial.
3. Inventario: crear SKU 1001, nombre Arroz, unidad UNIT, precio 4000, tasa 0. Registrar entrada inicial del producto con lote L001, cantidad 10 y costo 2500.
4. Punto de venta: buscar 1001, agregar producto, F9, efectivo 5000, confirmar. Esperado: total 4000, cambio 1000, inventario 9. Verificar Kardex.
5. Control de caja: cerrar con efectivo declarado = fondo + 4000 si no hubo otras operaciones. Respaldo en cola.

## Advertencias
No configure POS_SYNC_URL en una instalación de prueba. No usar datos comerciales reales. Falta validar compilación Rust, dependencias transitivas, empaquetado, firma/notarización y ejecución en sistemas objetivo. Si aparece un error, guardar salida completa de `cargo check --workspace` o `npm run ui:build`. No desactivar Gatekeeper globalmente. Los datos no están en la carpeta de código; se resuelven con directories y no deben borrarse al actualizar. La serie DEMO no autoriza facturación fiscal. No se incluye Cargo.lock ni package-lock.json porque el entorno no pudo descargar dependencias. Los borradores de carrito/solicitudes pendientes no sobreviven a un reinicio; verificar ventas antes de repetir una operación interrumpida. El flujo de recuperación, anulaciones auditadas, usuarios/PIN, hardware IPC, PDF, DIAN y compras/devoluciones completas continúan pendientes. La impresión de ventana depende de WebView y no es un ticket ESC/POS certificado.
