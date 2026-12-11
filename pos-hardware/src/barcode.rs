use crate::{HardwareError,Result,transport::SerialConfig};
use rust_decimal::Decimal;
use std::{time::{Duration,Instant}};
#[derive(Debug,Clone,PartialEq,Eq)]
pub enum Barcode { Standard(String), Weighted{product:String, value:Decimal, kind:LabelKind} }
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum LabelKind { Weight, Price }
#[derive(Debug,Clone)]
pub struct LabelProfile {pub prefix:String,pub product_digits:usize,pub value_digits:usize,pub decimals:u32,pub kind:LabelKind}
pub fn valid_gtin(s:&str)->bool {
    if !matches!(s.len(),8|12|13|14)||!s.bytes().all(|b|b.is_ascii_digit()){return false;}
    let sum:u32=s.bytes().rev().enumerate().map(|(i,b)|u32::from(b-b'0')*if i%2==0{1}else{3}).sum(); sum%10==0
}
pub fn decode(s:&str,profiles:&[LabelProfile])->Result<Barcode>{
    if !valid_gtin(s){return Err(HardwareError::Invalid("GTIN checksum"));}
    for p in profiles {if p.prefix.is_empty()||!p.prefix.bytes().all(|b|b.is_ascii_digit())||p.product_digits==0||p.value_digits==0||p.prefix.len().checked_add(p.product_digits).and_then(|n|n.checked_add(p.value_digits))!=Some(12)||p.decimals>6{return Err(HardwareError::Invalid("label profile"));}}
    let mut matches=profiles.iter().filter(|p|s.len()==13&&s.starts_with(&p.prefix));
    if let Some(p)=matches.next(){if matches.next().is_some(){return Err(HardwareError::Invalid("ambiguous label profile"));}let start=p.prefix.len();let end=start+p.product_digits;let value=s[end..12].parse::<i64>().map_err(|_|HardwareError::Invalid("label value"))?;if value<=0{return Err(HardwareError::Invalid("zero label value"));}return Ok(Barcode::Weighted{product:s[start..end].into(),value:Decimal::new(value,p.decimals),kind:p.kind});}
    Ok(Barcode::Standard(s.into()))
}
pub trait BarcodeReader {fn next_code(&mut self)->Result<String>;}
/// Feed only characters from a dedicated scan input; no global keyboard hook.
pub struct KeyboardWedge {buffer:String,last:Option<Instant>,gap:Duration}
impl KeyboardWedge {
    pub fn new(gap:Duration)->Result<Self>{if gap.is_zero(){return Err(HardwareError::Invalid("scan gap"));}Ok(Self{buffer:String::new(),last:None,gap})}
    pub fn feed(&mut self,c:char)->Result<Option<String>>{
        let now=Instant::now();if self.last.is_some_and(|t|now.duration_since(t)>self.gap){self.buffer.clear();}self.last=Some(now);
        if c=='\r'||c=='\n'{let s=std::mem::take(&mut self.buffer);if s.is_empty(){return Ok(None);}if !valid_gtin(&s){return Err(HardwareError::Invalid("scan checksum"));}return Ok(Some(s));}
        if !c.is_ascii_digit()||self.buffer.len()>=14{self.buffer.clear();return Err(HardwareError::Invalid("scan character or length"));}self.buffer.push(c);Ok(None)
    }
}
/// Bounded line reader; on failure caller must reconnect or resynchronize input.
pub(crate) fn read_frame(port:&mut dyn serialport::SerialPort, limit:usize, timeout:Duration)->Result<Vec<u8>>{
    let start=Instant::now();let mut out=Vec::new();let mut b=[0u8;1];
    while start.elapsed()<timeout {let remaining=timeout.saturating_sub(start.elapsed());if remaining.is_zero(){break;}port.set_timeout(remaining.min(Duration::from_millis(100)))?;match port.read(&mut b){Ok(0)=>return Err(HardwareError::Unavailable),Ok(_)=>{if b[0]==b'\r'||b[0]==b'\n'{if !out.is_empty(){return Ok(out);}continue;}if out.len()>=limit{return Err(HardwareError::Invalid("frame too long"));}out.push(b[0]);},Err(e) if matches!(e.kind(),std::io::ErrorKind::TimedOut|std::io::ErrorKind::Interrupted)=>{},Err(e)=>return Err(e.into())}}
    Err(HardwareError::Timeout)
}
pub struct SerialScanner {port:Box<dyn serialport::SerialPort>,timeout:Duration, failed:bool}
impl SerialScanner {pub fn open(c:&SerialConfig)->Result<Self>{Ok(Self{port:c.open()?,timeout:c.timeout,failed:false})}}
impl BarcodeReader for SerialScanner {fn next_code(&mut self)->Result<String>{if self.failed{return Err(HardwareError::Unavailable);}let b=match read_frame(&mut *self.port,14,self.timeout){Ok(b)=>b,Err(e)=>{self.failed=true;return Err(e);}};let s=String::from_utf8(b).map_err(|_|HardwareError::Invalid("scan encoding"))?;if !valid_gtin(&s){return Err(HardwareError::Invalid("scan checksum"));}Ok(s)}}
