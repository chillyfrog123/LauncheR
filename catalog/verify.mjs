import {createHash, createPublicKey, verify} from "node:crypto";
import {readFileSync} from "node:fs";
import assert from "node:assert/strict";
const read = file => readFileSync(new URL(file,import.meta.url));
const json = file => JSON.parse(read(file));
const point = Buffer.from(read("public-key.hex").toString().trim(),"hex");
assert.equal(point.length,65);
assert.equal(point[0],4);
const key = createPublicKey({format:"jwk",key:{
  kty:"EC",crv:"P-256",x:point.subarray(1,33).toString("base64url"),y:point.subarray(33).toString("base64url")
}});
const {payload,signature} = json("catalog.json");
assert(verify("sha256",Buffer.from(payload),{key,dsaEncoding:"ieee-p1363"},Buffer.from(signature,"hex")),"Signature mismatch");
const signed = JSON.parse(payload);
const source = json("source.json");
const names = new Set();
const identifier = /^[a-zA-Z0-9-]{1,48}$/;
assert(Number.isSafeInteger(source.revision) && source.revision>0);
for (const item of source.plugins){
  assert(identifier.test(item.name));
  assert(!names.has(item.name.toLowerCase()));
  names.add(item.name.toLowerCase());
  for(const v of [item.version,item.min_launcher,item.min_app]) assert(/^\d+\.\d+\.\d+$/.test(v));
  assert(/^[a-zA-Z0-9_.-]+$/.test(item.app_tag));
  const file = item.name+".json";
  const data = read(file);
  assert(data.length<=65536);
  const manifest = JSON.parse(data);
  assert.deepEqual(Object.keys(manifest).sort(),["name","tabs"]);
  assert.equal(manifest.name,item.name);
  assert(manifest.tabs.length>=1 && manifest.tabs.length<=64);
  const ids=new Set();
  for(const t of manifest.tabs){
    assert(Object.keys(t).every(k=>["label","id","aliases"].includes(k)));
    assert(identifier.test(t.id) && !ids.has(t.id));
    ids.add(t.id);
    assert(typeof t.label==="string" && t.label.trim() && Buffer.byteLength(t.label)<=80);
    const aliases=t.aliases??[];
    assert(Array.isArray(aliases) && aliases.length<=32 && aliases.every(a=>typeof a==="string" && a.trim() && Buffer.byteLength(a)<=80));
  }
  item.sha256=createHash("sha256").update(data).digest("hex").toUpperCase();
}
assert.deepEqual(source,signed);
console.log("Verified signed catalog revision",signed.revision,"with",signed.plugins.length,"plugins");
