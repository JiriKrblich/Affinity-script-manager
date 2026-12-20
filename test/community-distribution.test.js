const test = require("node:test");
const assert = require("node:assert/strict");
const {createHash} = require("node:crypto");
const {createDistribution, parseIndex} = require("../community-distribution");
const url = "https://raw.githubusercontent.com/JiriKrblich/Affinity-Community-Scripts/main/scripts/test.js";
const metadata = {id:"test",version:"1",source:"official"};
const item = {...metadata,url,sha256:createHash("sha256").update("ok").digest("hex"),
  downloads:12,week:2,month:7,tag:"scripts-"+"a".repeat(40)};
const manifest = {schema:1,entries:[item]};

function fixture(status=200,body="ok",fallback="ok") {
  const calls = [];
  const api = createDistribution("official", async raw=>{
    calls.push(raw);
    return new Response(fallback);
  }, async path=>{
    calls.push(path);
    return path.endsWith(".json") ? Response.json(manifest) : new Response(body,{status});
  });
  return {calls,api};
}
test("one index request, no release access until download",async()=>{
  const {calls,api} = fixture();
  await Promise.all([api.refresh(),api.statistics()]);
  assert.equal(calls.length,1);
  assert.equal((await api.statistics())[0].week,2);
  assert.equal(await api.read(url,metadata),"ok");
  assert.equal(calls.length,2);
  assert.equal(calls[1],"https://github.com/JiriKrblich/Affinity-Community-Scripts/releases/download/"+item.tag+"/test-v1.js");
});
test("failed release transport permits only an identical raw copy",async()=>{
  assert.equal(await fixture(503).api.read(url,metadata),"ok");
  await assert.rejects(fixture(503,"","bad").api.read(url,metadata),/checksum/);
  const {calls,api}=fixture(200,"bad");
  await assert.rejects(api.read(url,metadata),/checksum/);
  assert.equal(calls.length,2);
});
test("reject stale versions, mismatched paths, ambiguous entries and injected tags",async()=>{
  const {calls,api}=fixture();
  await assert.rejects(api.read(url,{...metadata,version:"2"}));
  await assert.rejects(api.read(url+"x",metadata));
  assert.equal(calls.length,1);
  assert.throws(()=>parseIndex({schema:1,entries:[item,item]}));
  assert.throws(()=>parseIndex({schema:1,entries:[{...item,tag:"../../other"}]}));
});
test("custom catalogs retain direct downloads",async()=>{
  const {calls,api}=fixture();
  await api.read(url,{...metadata,source:"custom"});
  assert.deepEqual(calls,[url]);
});
test("updates preserve the previous file and abort if the backup cannot be saved",async t=>{
  const fs = require("node:fs/promises");
  const path = require("node:path");
  const {writeCommunityScript} = require("../community-distribution");
  const dir = await fs.mkdtemp(path.join(require("node:os").tmpdir(),"asm-update-"));
  t.after(()=>fs.rm(dir,{recursive:true,force:true}));
  const target = path.join(dir,"sample.js");
  await writeCommunityScript(target,"one");
  await writeCommunityScript(target,"two");
  assert.equal(await fs.readFile(target+".bak","utf8"),"one");
  await fs.unlink(target+".bak");
  await fs.mkdir(target+".bak");
  await assert.rejects(writeCommunityScript(target,"three"));
  assert.equal(await fs.readFile(target,"utf8"),"two");
  assert.equal((await fs.readdir(dir)).length,2);
});
test("availability uses a single catalog request and never probes release assets",async()=>{
  const {calls,api}=fixture();
  const entry = {...metadata,_source:"official"};
  assert(await api.available(url,entry));
  assert.equal(await api.available(url,{...entry,id:"unknown"}),false);
  assert.equal(calls.length,1);
});
test("outages use pinned files only and never invent counts or override removals",async()=>{
  const [id,pin] = Object.entries(require("../community-checksums.json"))[0];
  const entry = {id,version:pin.version,_source:"official"};
  const path = "https://raw.githubusercontent.com/JiriKrblich/Affinity-Community-Scripts/main/"+pin.path;
  const api = createDistribution("official",async()=>new Response("changed"),async()=>new Response(null,{status:503}));
  assert(await api.available(path,entry));
  assert.equal(await api.available(path+"x",entry),false);
  assert.deepEqual(await api.statistics(),[]);
  await assert.rejects(api.read(path,{...entry,source:"official"}),/checksum/);
  assert.equal(await fixture().api.available(path,entry),false);
});
