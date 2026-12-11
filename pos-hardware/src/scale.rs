use crate::{HardwareError,Result,barcode::read_frame,transport::SerialConfig};
use rust_decimal::Decimal;
use std::{io::Write,time::Duration};
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Unit { Kg, Gram }
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Weight {pub kilograms:Decimal}
pub trait Scale {fn read_weight(&mut self)->Result<Weight>;}
/// Explicit ASCII protocol: ST,GS,+001.250,kg or US,GS,+001.250,kg.
/// GS= gross, NT=net; configure which is accepted. No guessed stability.
#[derive(Debug,Clone)]
pub struct ScaleProtocol {pub request:Vec<u8>,pub require_net:bool,pub max_kg:Decimal}
impl ScaleProtocol {
    pub fn parse(&self,frame:&[u8])->Result<Weight>{
        let s=std::str::from_utf8(frame).map_err(|_|HardwareError::Invalid("scale encoding"))?;
        let fields:Vec<_>=s.split(',').map(str::trim).collect();if fields.len()!=4{return Err(HardwareError::Invalid("scale frame"));}
        match fields[0]{"ST"=>{},"US"=>return Err(HardwareError::Unstable),_=>return Err(HardwareError::Invalid("scale status"))};
        if fields[1] != (if self.require_net{"NT"}else{"GS"}){return Err(HardwareError::Invalid("weight mode"));}
        let v=fields[2].strip_prefix('+').unwrap_or(fields[2]);if v.is_empty()||!v.bytes().all(|b|b.is_ascii_digit()||b==b'.')||v.bytes().filter(|&b|b==b'.').count()>1{return Err(HardwareError::Invalid("weight number"));}
        let raw=Decimal::from_str_exact(v).map_err(|_|HardwareError::Invalid("weight number"))?;
        let kg=match fields[3]{"kg"=>raw,"g"=>raw.checked_div(Decimal::from(1000)).ok_or(HardwareError::Invalid("weight conversion"))?,_=>return Err(HardwareError::Invalid("weight unit"))};
        if kg<Decimal::ZERO||kg>self.max_kg||kg.round_dp(3)!=kg{return Err(HardwareError::Invalid("weight range or precision"));}Ok(Weight{kilograms:kg})
    }
}
pub struct SerialScale {port:Box<dyn serialport::SerialPort>,protocol:ScaleProtocol,timeout:Duration,failed:bool}
impl SerialScale {pub fn open(c:&SerialConfig,p:ScaleProtocol)->Result<Self>{if p.max_kg<=Decimal::ZERO||p.request.len()>64{return Err(HardwareError::Invalid("scale profile"));}Ok(Self{port:c.open()?,protocol:p,timeout:c.timeout,failed:false})}}
impl Scale for SerialScale {fn read_weight(&mut self)->Result<Weight>{if self.failed{return Err(HardwareError::Unavailable);}self.port.clear(serialport::ClearBuffer::Input)?;if !self.protocol.request.is_empty(){self.port.set_timeout(self.timeout)?;if let Err(e)=self.port.write_all(&self.protocol.request).and_then(|_|self.port.flush()){self.failed=true;return Err(e.into());}}let b=match read_frame(&mut *self.port,128,self.timeout){Ok(b)=>b,Err(e)=>{self.failed=true;return Err(e);}};self.protocol.parse(&b)}}
