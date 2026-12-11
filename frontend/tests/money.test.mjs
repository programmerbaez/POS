import test from 'node:test';import assert from 'node:assert/strict';import {scaled,line,split,decimal} from '../src/money.mjs';
test('peso e impuesto exactos',()=>assert.equal(line('12000','0.750','0.19').total,10710000000n));
test('redondeo igual a Rust',()=>assert.equal(line('0.000001','0.500','0').total,1n));
test('pago mixto y cambio',()=>{const p=split(scaled('85000'),'30000','15000','50000','a','b');assert.equal(decimal(p.change),'10000.000000');assert.equal(p.payments.length,3)});
test('rechazos',()=>{assert.throws(()=>scaled('0.0000001'));assert.throws(()=>split(100n,'0','0','0','',''));assert.throws(()=>split(scaled('10'),'10','0','0','',''));assert.throws(()=>line('1','1','0','2'))});
