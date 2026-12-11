use crate::{HardwareError, Result};
use std::{io::Write, net::{SocketAddr, TcpStream}, time::Duration};
use rusb::{Context, UsbContext, DeviceHandle};

pub trait Transport: Send { fn send(&mut self, bytes: &[u8]) -> Result<()>; }
fn write_output(w: &mut impl Write, bytes: &[u8]) -> Result<()> {
    w.write_all(bytes).and_then(|_| w.flush()).map_err(|e| HardwareError::Uncertain(e.to_string()))
}
pub struct TcpTransport(TcpStream);
impl TcpTransport {
    pub fn connect(addr: SocketAddr, timeout: Duration) -> Result<Self> {
        if timeout.is_zero() { return Err(HardwareError::Invalid("timeout")); }
        let stream = TcpStream::connect_timeout(&addr, timeout)?;
        stream.set_write_timeout(Some(timeout))?;
        Ok(Self(stream))
    }
}
impl Transport for TcpTransport { fn send(&mut self, b: &[u8]) -> Result<()> { write_output(&mut self.0,b) } }
#[derive(Debug, Clone)]
pub struct SerialConfig { pub port: String, pub baud: u32, pub timeout: Duration, pub data_bits: serialport::DataBits, pub parity: serialport::Parity, pub stop_bits: serialport::StopBits, pub flow: serialport::FlowControl }
impl SerialConfig {
    pub fn standard(port: String, baud: u32, timeout: Duration) -> Self { Self {port,baud,timeout,data_bits:serialport::DataBits::Eight,parity:serialport::Parity::None,stop_bits:serialport::StopBits::One,flow:serialport::FlowControl::None} }
    pub fn open(&self) -> Result<Box<dyn serialport::SerialPort>> {
        if self.port.is_empty() || self.baud == 0 || self.timeout.is_zero() { return Err(HardwareError::Invalid("serial config")); }
        Ok(serialport::new(&self.port,self.baud).timeout(self.timeout).data_bits(self.data_bits).parity(self.parity).stop_bits(self.stop_bits).flow_control(self.flow).open()?)
    }
}
pub struct SerialTransport(Box<dyn serialport::SerialPort>);
impl SerialTransport { pub fn open(cfg: &SerialConfig) -> Result<Self> { Ok(Self(cfg.open()?)) } }
impl Transport for SerialTransport { fn send(&mut self,b:&[u8])->Result<()> { write_output(&mut self.0,b) } }
#[cfg(target_os="windows")]
pub fn platform_port_hint()-> &'static str { "COM3 (select actual COM port in Device Manager)" }
#[cfg(target_os="macos")]
pub fn platform_port_hint()-> &'static str { "/dev/cu.usbserial-* (select actual callout device)" }
#[cfg(not(any(target_os="windows",target_os="macos")))]
pub fn platform_port_hint()-> &'static str { "/dev/ttyUSB*" }
pub fn serial_ports()->Result<Vec<serialport::SerialPortInfo>> { Ok(serialport::available_ports()?) }

#[derive(Debug, Clone, Copy)]
pub struct UsbConfig { pub vendor:u16, pub product:u16, pub bus:u8, pub address:u8, pub interface:u8, pub alternate:u8, pub endpoint:u8, pub timeout:Duration }
pub struct UsbTransport { handle: DeviceHandle<Context>, cfg: UsbConfig }
impl UsbTransport {
    pub fn open(cfg: UsbConfig)->Result<Self> {
        if cfg.timeout.is_zero() || cfg.endpoint & 0x80 != 0 || cfg.endpoint & 0x0f == 0 { return Err(HardwareError::Invalid("USB bulk OUT endpoint")); }
        let ctx=Context::new()?;
        for dev in ctx.devices()?.iter() {
            let d=dev.device_descriptor()?;
            if d.vendor_id()!=cfg.vendor || d.product_id()!=cfg.product || dev.bus_number()!=cfg.bus || dev.address()!=cfg.address {continue;}
            let active=dev.active_config_descriptor()?;
            let valid=active.interfaces().any(|iface| iface.descriptors().any(|i| i.interface_number()==cfg.interface && i.setting_number()==cfg.alternate && i.endpoint_descriptors().any(|e| e.address()==cfg.endpoint && e.transfer_type()==rusb::TransferType::Bulk)));
            if !valid { return Err(HardwareError::Invalid("USB interface/endpoint")); }
            let handle=dev.open()?;
            // Do not detach OS drivers automatically.
            handle.claim_interface(cfg.interface)?;
            if cfg.alternate != 0 { handle.set_alternate_setting(cfg.interface,cfg.alternate)?; }
            return Ok(Self{handle,cfg});
        }
        Err(HardwareError::Unavailable)
    }
}
impl Transport for UsbTransport {
    fn send(&mut self,b:&[u8])->Result<()> {
        for chunk in b.chunks(4096) {
            match self.handle.write_bulk(self.cfg.endpoint,chunk,self.cfg.timeout) {
                Ok(n) if n==chunk.len()=>{},
                Ok(n)=>return Err(HardwareError::Uncertain(format!("short USB write: {n}"))),
                Err(e)=>return Err(HardwareError::Uncertain(e.to_string())),
            }
        } Ok(())
    }
}
impl Drop for UsbTransport { fn drop(&mut self) { let _=self.handle.release_interface(self.cfg.interface); } }
