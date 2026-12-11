#![forbid(unsafe_code)]
use rust_decimal::{Decimal, RoundingStrategy, prelude::ToPrimitive};
use serde::{Serialize, Deserialize};
use thiserror::Error;
#[derive(Debug, Error)]
pub enum DomainError {
    #[error("Invalid value or precision: {0}")] Invalid(&'static str),
    #[error("Arithmetic overflow")] Overflow,
}
fn encode(value: Decimal, scale: u32) -> Result<i64, DomainError> {
    if value < Decimal::ZERO || value.scale() > scale && value.round_dp(scale) != value { return Err(DomainError::Invalid("decimal")); }
    value.checked_mul(Decimal::from(10_i64.pow(scale))).and_then(|v| v.to_i64()).ok_or(DomainError::Overflow)
}
pub fn money(v: Decimal) -> Result<i64, DomainError> { encode(v,6) }
pub fn quantity(v: Decimal) -> Result<i64, DomainError> { let q=encode(v,3)?; if q==0 || q>1_000_000_000_000_000 {return Err(DomainError::Invalid("quantity"));} Ok(q) }
pub fn decode(v:i64, scale:u32)->Decimal { Decimal::new(v,scale) }
pub fn weighted_cost(old_qty:i64, old_cost:i64, incoming_qty:i64, incoming_cost:i64)->Result<i64,DomainError>{
    if old_qty<0 || old_cost<0 || incoming_qty<=0 || incoming_cost<0 {return Err(DomainError::Invalid("cost"));}
    let a=Decimal::from(old_qty).checked_mul(Decimal::from(old_cost)).ok_or(DomainError::Overflow)?;
    let b=Decimal::from(incoming_qty).checked_mul(Decimal::from(incoming_cost)).ok_or(DomainError::Overflow)?;
    let d=old_qty.checked_add(incoming_qty).ok_or(DomainError::Overflow)?;
    a.checked_add(b).and_then(|v|v.checked_div(Decimal::from(d))).and_then(|v|v.round_dp_with_strategy(0,RoundingStrategy::MidpointAwayFromZero).to_i64()).ok_or(DomainError::Overflow)
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaleItem { pub product_id:String, pub quantity:Decimal, pub discount:Decimal }
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum PaymentMethod { Cash, Card, Transfer }
impl PaymentMethod { pub fn as_str(self)-> &'static str { match self { Self::Cash=>"CASH", Self::Card=>"CARD", Self::Transfer=>"TRANSFER" } } }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payment { pub method:PaymentMethod, pub amount:Decimal, pub tendered:Decimal, pub reference:Option<String> }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaleRequest { pub request_id:String, pub session_id:String, pub customer_id:Option<String>, pub series_id:String, pub items:Vec<SaleItem>, pub payments:Vec<Payment> }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaleReceipt { pub sale_id:String, pub invoice_id:String, pub number:i64, pub total:Decimal, pub change:Decimal }
#[derive(Debug, Clone, Serialize)]
pub struct LineTotals { pub subtotal:i64, pub discount:i64, pub tax:i64, pub total:i64 }
pub fn line_totals(q:i64, price:i64, discount:i64, tax_ppm:i64)->Result<LineTotals,DomainError>{
    if q<=0 || price<0 || discount<0 || !(0..=1_000_000).contains(&tax_ppm) {return Err(DomainError::Invalid("line"));}
    let round=|v:Decimal| money(v.round_dp_with_strategy(6,RoundingStrategy::MidpointAwayFromZero));
    let subtotal=round(decode(q,3).checked_mul(decode(price,6)).ok_or(DomainError::Overflow)?)?;
    if discount>subtotal {return Err(DomainError::Invalid("discount"));}
    let tax=round(decode(subtotal-discount,6).checked_mul(decode(tax_ppm,6)).ok_or(DomainError::Overflow)?)?;
    let total=(subtotal-discount).checked_add(tax).ok_or(DomainError::Overflow)?;
    Ok(LineTotals{subtotal,discount,tax,total})
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn precision(){assert_eq!(quantity(Decimal::new(750,3)).unwrap(),750);assert!(money(Decimal::new(1,7)).is_err());assert_eq!(line_totals(750,12_000_000,0,190_000).unwrap().total,10_710_000);}
 #[test] fn average(){assert_eq!(weighted_cost(100_000,2_000_000,50_000,2_600_000).unwrap(),2_200_000);}
}
