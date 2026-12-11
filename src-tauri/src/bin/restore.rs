fn main()->anyhow::Result<()> {
 let a:Vec<_>=std::env::args_os().skip(1).collect();
 if a.len()!=3{anyhow::bail!("Usage: restore <archive.zst> <sha256> <new-database-path>")}
 let digest=a[1].to_str().ok_or_else(||anyhow::anyhow!("invalid checksum"))?;
 pos_sync::restore_to_new_file(std::path::Path::new(&a[0]),digest,std::path::Path::new(&a[2]))?;
 println!("Verified database restored to new path");Ok(())
}
