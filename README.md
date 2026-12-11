# Supermarket POS — Fase 1
Workspace de diseño y migración SQLite. No es todavía una aplicación ejecutable de caja.

## Verificación
`python tests/schema_test.py` (Python solo para pruebas de desarrollo, no para distribución). Ejecutar primero connection_pragmas.sql fuera de transacción y después 001_initial_schema.sql una sola vez; comprobar user_version. En fase 2 se implementará el gestor de migraciones y configuración por conexión. No usar executescript sobre transacciones de negocio.

## Contrato de datos
- Importes monetarios, precios y costos: INTEGER en millonésimas de la moneda (escala 6). Cantidades: INTEGER en milésimas de unidad (escala 3). Impuestos: partes por millón. Rust Decimal exclusivamente para cálculos, conversión comprobada a i64; redondeo explícito según moneda y reglas fiscales, rechazar overflow. Ejemplo 12500 COP = 12500000000; 0.750 kg = 750. Los importes fiscales se redondean según la moneda/jurisdicción, no según la escala de almacenamiento.
- Fechas UTC con formato uniforme SQLite YYYY-MM-DD HH:MM:SS; vencimiento fecha local ISO. UUID v7 como TEXT. Secuencia estable de Kardex independiente del reloj.
- Stock derivado de último movimiento por producto/sucursal y por lote. FIFO por received_at e id, excluir vencidos; FEFO opcional futuro. Costo promedio ponderado en Rust; salidas conservan promedio, costo de lote separado. No utilizar REAL.
- process_sale debe usar BEGIN IMMEDIATE y una sola transacción: validar sesión y permisos, registrar evento y venta DRAFT, líneas, movimientos/allocations, pagos, numeración, factura, outbox, cambiar a COMMITTED y confirmar. No persistir DRAFT entre transacciones. Impresión posterior al commit. request_id e idempotency_key deben sobrevivir reintentos.
- Las restricciones SQL no reemplazan reglas de dominio: validar FIFO, promedio, formatos, permisos, autorizaciones, moneda, correspondencias de sucursal, integridad de compras/devoluciones y totales de devolución antes del commit. SQLite no tiene trigger al commit; acceso de escritura exclusivo de pos-db. Sincronización multi-caja desconectada exige asignación de stock por terminal o coordinación local; no se garantiza stock global con bases independientes.
- Outbox: claim con lease, reintentos, recuperación de lease vencido, idempotencia remota. No asumir que API fiscal admite idempotencia; reconciliar resultados ambiguos. Factura local no equivale a validación fiscal; normativa por país pendiente.
- Cierre calcula efectivo neto, crea backup_jobs en la misma transacción. Worker futuro VACUUM INTO, zstd, checksum, escritura temporal y rename; restaurar y verificar. No copiar archivo SQLite activo sin WAL.
- PIN y contraseñas Argon2id con salt aleatorio; sin credenciales predeterminadas. Auditoría append-only no protege contra administrador del sistema con acceso directo al archivo; proteger permisos y copias.
- Dependencias directas propuestas fijadas en workspace; solo rusqlite activada en fase 1. Cargo.lock y verificación de resolución/compilación pendientes (no hay cargo en entorno de generación). No son versiones declaradas últimas ni auditadas. Configuración Tauri preliminar; aún no existe frontend compilado ni binario.

## Fase 2
`pos-core` implementa cantidades, importes, impuestos y costo ponderado con Decimal. `pos-db` abre SQLite con pool y migraciones, y ejecuta `process_sale` con BEGIN IMMEDIATE, RBAC, FIFO, pagos, auditoría de descuento, numeración, factura interna JSON y outbox atómicos. El actor debe provenir de una sesión autenticada de confianza. `request_id` UUID debe conservarse al reintentar; la misma solicitud serializada retorna el recibo existente. La migración 002 conserva el esquema anterior.

Contrato: precio de catálogo antes de impuestos; redondeo por línea a seis decimales, cantidades a tres. Serie de documento tipo SALE; fechas de lote ISO YYYY-MM-DD y fecha de recepción ordenable ISO UTC. Zonas admitidas UTC y America/Bogota. El JSON es interno, no una factura electrónica DIAN validada. El pago externo es una referencia declarada, no una autorización bancaria. El costo ponderado es una función de dominio, todavía no existe un flujo completo de recepción de compras. Autenticación, limitación de intentos PIN, apertura/cierre de caja por servicio, devoluciones, hardware e IPC quedan pendientes. El archivo SQLite debe protegerse con permisos del sistema; no es cifrado. La inicialización debe realizarse por una sola instancia antes de abrir otras conexiones de aplicación.

Pruebas: `python3 tests/schema_test.py` (5 aprobadas en el entorno de entrega); `cargo test -p pos-core -p pos-db` (pruebas incluidas, no ejecutadas: Cargo no disponible). `cargo check --workspace` y `cargo generate-lockfile` pendientes. No es un ejecutable listo para producción.

## Fase 3 — Hardware

Código acumulativo de fases 1–3. `pos-hardware` no modifica SQLite ni requiere Tauri.

- `transport`: TCP directo (dirección IP y puerto, normalmente 9100), serial configurable y USB bulk OUT con selección explícita de bus/dirección/VID/PID/interfaz/endpoint. No se desasocian controladores del SO. En Windows USB directo puede requerir WinUSB; en macOS el controlador del sistema puede impedir reclamar la interfaz. No hay integración con spooler Windows/CUPS en esta fase.
- `printer`: ESC/POS, 32/48 columnas nominales, corte opcional, comprobante local, copia explícita, texto ASCII transliterado y filtrado de caracteres de control. No es factura tributaria. La impresora puede usar diferentes columnas o comandos según modelo.
- `CashDrawer`: ESC p, pines 2/5, pulsos configurados en unidades nominales de 2 ms. Verificar manual, voltaje y límites antes de usar; nunca conectar a Ethernet. La capa IPC futura debe autorizar y auditar antes de ejecutar y limitar frecuencia. No reintentar automáticamente.
- `barcode`: GTIN-8/12/13/14, preservación de ceros, validación de dígito, perfiles de peso/precio configurables y detección de prefijos ambiguos. HID tipo teclado requiere entrada dedicada en frontend (no captura global ni acceso HID raw). Serial ASCII delimitado CR/LF. UPC-E no soportado.
- `scale`: protocolo específico ASCII `ST,GS,+001.250,kg` o `ST,NT,750,g`, CR/LF; `US` significa inestable. Configurar trama de consulta o modo continuo, velocidad, paridad, etc. Rechaza peso negativo, fuera de rango o con precisión mayor a 3 decimales en kg. No es un driver universal ni certificación metrológica. El equipo real debe usar exactamente el formato soportado o necesitará otro adaptador.

### Ejemplo Rust (impresora TCP)

```rust
use pos_hardware::{printer::{EscPos,Paper,ReceiptPrinter,Receipt,ReceiptLine},transport::TcpTransport};
use rust_decimal::Decimal;
use std::time::Duration;
fn example() -> Result<(), Box<dyn std::error::Error>> {
    let transport = TcpTransport::connect("192.168.1.50:9100".parse()?, Duration::from_secs(2))?;
    let mut printer = EscPos::new(transport, Paper::Mm80, true);
    printer.print(&Receipt { merchant: "Mercado".into(), reference: "POS-001".into(), lines: vec![ReceiptLine { name: "Arroz".into(), quantity: Decimal::ONE, total: Decimal::from(2000) }], total: Decimal::from(2000), change: Decimal::ZERO, copy: false })?;
    Ok(())
}
```

### Integración y seguridad

Ejecutar I/O bloqueante fuera del hilo UI (worker dedicado o spawn_blocking), serializar operaciones por dispositivo y proteger endpoints de red contra acceso no autorizado. Confirmar venta antes de imprimir. Una escritura exitosa no confirma que salió papel; `Uncertain` requiere revisión y una reimpresión marcada como copia. No reintentar pulsos de gaveta automáticamente. Ante timeout/error de trama serial, reabrir y resincronizar el dispositivo; validar con hardware real. En flujo continuo puede recibirse una trama parcial después de limpiar el buffer; rechazarla y volver a medir. La implementación no controla la estabilidad física independientemente del indicador del equipo.

### Verificación

`cargo test -p pos-hardware` ejecuta siete pruebas de protocolo sin periféricos; aún no ejecutadas porque Rust/Cargo no están disponibles en el entorno de entrega. `python3 tests/schema_test.py` pasó 5/5 en esta fase. No se ha probado hardware físico, compilación Windows/macOS, ni generado Cargo.lock. Las fases 4 y 5 siguen pendientes. No se modificaron los servicios previos de compra/devolución/caja pendientes de la fase 2.

## Fase 4 — Backend local y workers

- `src-tauri`: aplicación ejecutable, bloqueo exclusivo de instancia, rutas `directories`, comandos IPC tipados, sesión local con expiración por inactividad (30 minutos), autenticación Argon2 y limitación temporal de intentos en memoria. `bootstrap` crea una única cuenta administradora y una sucursal COP/America/Bogota, sin credenciales predeterminadas. No es un asistente visual todavía.
- IPC: `bootstrap`, `login`, `logout`, `terminals`, `open_cash`, `close_cash`, `lookup_product`, `process_sale`, `sync_status`, `serial_devices`. Identidad tomada del backend. Operaciones SQLite y serial fuera del hilo gráfico. No se exponen SQL arbitrario ni pulsos de gaveta.
- `pos-sync`: reclamo atómico con lease de 120 s, timeout HTTP de 30 s, recuperación de leases vencidos, backoff de hasta 1 hora y máximo 20 intentos. `POS_SYNC_URL` es opcional y debe ser HTTPS; sin configuración no se transmiten documentos. El servidor debe implementar idempotencia persistente por `Idempotency-Key` y responder JSON `{ "remote_id": "...", "idempotency_key": "..." }`. No es integración DIAN ni incluye autenticación de proveedor; no enviar datos reales a un endpoint no autorizado.
- Respaldos: un worker por instancia, `VACUUM INTO`, comprobación SQLite y FK, compresión zstd, SHA-256, sync del archivo y renombrado. Los trabajos RUNNING se recuperan al reiniciar. FAILED requiere intervención; no se eliminan respaldos automáticamente. Un corte entre renombrado y actualización de metadatos puede dejar archivos huérfanos. No se garantiza fsync del directorio en todas las plataformas.
- Restauración offline a archivo nuevo: `cargo run -p src-tauri --bin restore -- archivo.sqlite.zst SHA256 ruta-nueva.sqlite3`. Verificar el archivo y reconciliar numeración/outbox antes de sustituir una base detenida. Nunca sobrescribe una base existente. El checksum no es una firma ni protege contra manipulación deliberada.
- `frontend/dist/index.html` es exclusivamente una pantalla de diagnóstico de Fase 4; se reemplazará en Fase 5. No hay UI para registrar productos, usuarios, series, ni operaciones físicas todavía. La impresión, balanza, gaveta autorizada, PDF, integración fiscal, compras y devoluciones requieren trabajo adicional. Los permisos de IPC deben revisarse antes de distribución; rate limit no persiste reinicios y no sustituye una política completa de seguridad.

### Verificación
`python3 tests/phase4_test.py` ejecuta pruebas SQLite (incluye regresión, snapshot y lease). `cargo test -p pos-core -p pos-db -p pos-hardware -p pos-sync` y `cargo check -p src-tauri` quedan pendientes: Cargo no está disponible en el entorno de entrega. No hay validación nativa ni pruebas de red reales. `cargo run -p src-tauri` inicia la pantalla de diagnóstico tras instalar toolchain y requisitos de compilación de Tauri. El instalador final no requerirá Cargo ni Node, pero aún no se genera aquí.

# Fase 5 — Interfaz React/TypeScript

La raíz ahora contiene package.json y scripts para Tauri. Ver [COMPILAR.md](COMPILAR.md). Incluye configuración inicial, acceso, caja, búsqueda de catálogo, carrito y pagos mixtos, comprobante local, inventario/Kardex, entrada inicial y diagnóstico. Las operaciones usan IPC local; los cálculos de presentación usan BigInt y el backend Rust conserva la autoridad. La serie DEMO se excluye de transmisión. La interfaz no es una versión productiva: las pruebas de Rust y el empaquetado no se pudieron ejecutar, no hay gestión completa de usuarios/series fiscales ni anulaciones autorizadas, y el borrador no es persistente. No utilizar para ventas reales hasta completar y validar esos puntos.
