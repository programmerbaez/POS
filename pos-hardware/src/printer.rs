use crate::{transport::Transport, HardwareError, Result};
use rust_decimal::Decimal;
#[derive(Debug,Clone,Copy)]
pub enum Paper { Mm58, Mm80 }
impl Paper { pub fn columns(self)->usize {match self {Self::Mm58=>32,Self::Mm80=>48}} }
#[derive(Debug,Clone)]
pub struct ReceiptLine { pub name:String, pub quantity:Decimal, pub total:Decimal }
#[derive(Debug,Clone)]
pub struct Receipt { pub merchant:String, pub reference:String, pub lines:Vec<ReceiptLine>, pub total:Decimal, pub change:Decimal, pub copy:bool }
pub trait ReceiptPrinter { fn print(&mut self, receipt:&Receipt)->Result<()>; }
pub trait CashDrawer { fn pulse(&mut self, pin:DrawerPin,on_ticks:u8,off_ticks:u8)->Result<()>; }
#[derive(Debug,Clone,Copy)]
pub enum DrawerPin { Pin2, Pin5 }
pub struct EscPos<T> { transport:T, paper:Paper, cut:bool }
impl<T:Transport> EscPos<T> { pub fn new(transport:T,paper:Paper,cut:bool)->Self {Self{transport,paper,cut}} }
// ASCII fallback is deliberate: no assumptions about vendor code-page numbers.
fn printable(s:&str)->String { s.chars().map(|c| match c {'á'|'à'|'ä'=>'a','é'|'è'|'ë'=>'e','í'|'ì'|'ï'=>'i','ó'|'ò'|'ö'=>'o','ú'|'ù'|'ü'=>'u','ñ'=>'n','Á'=>'A','É'=>'E','Í'=>'I','Ó'=>'O','Ú'|'Ü'=>'U','Ñ'=>'N', c if c.is_ascii() && !c.is_ascii_control()=>c,_=>'?' }).collect() }
fn line(out:&mut Vec<u8>,s:&str,width:usize) { let s=printable(s); if s.is_empty(){out.push(b'\n');} else {for part in s.as_bytes().chunks(width){out.extend_from_slice(part);out.push(b'\n');}} }
pub fn encode_receipt(r:&Receipt,paper:Paper,cut:bool)->Result<Vec<u8>> {
    if r.lines.is_empty() || r.lines.len()>1000 || r.merchant.len()>256 || r.reference.len()>128 || r.total<Decimal::ZERO || r.change<Decimal::ZERO || r.lines.iter().any(|l| l.name.len()>256 || l.quantity<=Decimal::ZERO || l.total<Decimal::ZERO) {return Err(HardwareError::Invalid("receipt"));}
    let w=paper.columns(); let mut out=vec![0x1b,0x40,0x1b,0x61,1,0x1b,0x45,1];
    line(&mut out,&r.merchant,w); out.extend_from_slice(&[0x1b,0x45,0]);
    line(&mut out,"COMPROBANTE LOCAL",w); if r.copy {line(&mut out,"COPIA",w);}
    line(&mut out,&r.reference,w); out.extend_from_slice(&[0x1b,0x61,0]); line(&mut out,&"-".repeat(w),w);
    for l in &r.lines {line(&mut out,&l.name,w);line(&mut out,&format!("{} x | {}",l.quantity.normalize(),l.total.normalize()),w);}
    line(&mut out,&"-".repeat(w),w);out.extend_from_slice(&[0x1b,0x45,1]);line(&mut out,&format!("TOTAL {}",r.total.normalize()),w);out.extend_from_slice(&[0x1b,0x45,0]);line(&mut out,&format!("CAMBIO {}",r.change.normalize()),w);out.extend_from_slice(&[0x1b,0x64,4]);if cut {out.extend_from_slice(&[0x1d,0x56,0x00]);} Ok(out)
}
pub fn drawer_command(pin:DrawerPin,on:u8,off:u8)->Result<[u8;5]> {if !(1..=100).contains(&on)|| !(1..=250).contains(&off){return Err(HardwareError::Invalid("drawer pulse ticks"));} Ok([0x1b,0x70,match pin{DrawerPin::Pin2=>0,DrawerPin::Pin5=>1},on,off])}
impl<T:Transport> ReceiptPrinter for EscPos<T> {fn print(&mut self,r:&Receipt)->Result<()> {self.transport.send(&encode_receipt(r,self.paper,self.cut)?)} }
impl<T:Transport> CashDrawer for EscPos<T> {fn pulse(&mut self,p:DrawerPin,on:u8,off:u8)->Result<()> {self.transport.send(&drawer_command(p,on,off)?)} }
