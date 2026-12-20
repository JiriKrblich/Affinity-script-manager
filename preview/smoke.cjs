// Run with Electron. No real scripts, files, MCP calls or settings changes.
const { app } = require("electron");
const assert = require("node:assert/strict");
const pages = [
  "My Scripts",
  "Favorites",
  "Updates",
  "Community",
  "Code Editor",
  "Affinity Status",
  "Documentation",
  "Useful links",
  "Issues",
  "Settings",
];
const timeout = setTimeout(() => {
  console.error("Preview did not finish in time");
  app.exit(1);
}, 60000);
app.once("browser-window-created", (_, win) => {
  const browser = win.webContents;
  browser.setBackgroundThrottling(false);
  browser.once("did-finish-load", async () => {
    try {
      await browser.executeJavaScript(`new Promise(resolve=>{
 if(document.querySelector("nav button"))return resolve(true);
 const observer=new MutationObserver(()=>{observer.disconnect();resolve(true)});
 observer.observe(document.querySelector("nav"),{childList:true})
 })`);
      for (const page of pages) {
        const actual = await browser.executeJavaScript(`(()=>{
 const page=${JSON.stringify(page)};
 document.querySelector('nav [data-a="page:'+page+'"]').click();
 return document.querySelector("main").textContent.trim()?document.body.dataset.page:null;
 })()`);
        assert.equal(actual, page);
      }
      await browser.executeJavaScript(`(()=>{
 const find=selector=>document.querySelector(selector);
 const click=action=>find('[data-a="'+action+'"]').click();
 const expect=(ok,message)=>{if(!ok)throw new Error(message)};
 const search=value=>{const input=find("#search input");input.value=value;input.dispatchEvent(new Event("input"))};
 click("reset");
 const buttons=document.querySelectorAll("dialog .dialog-actions button");
 expect(buttons.length===2 && buttons[0].offsetTop===buttons[1].offsetTop,"Reset buttons share a row");
 click("cancel");
 click("page:My Scripts");
 const row=find("main [data-script]");
 const id=row.dataset.script;
 click("select:"+id);
 expect(!find("aside").hidden,"Inspector");
 click("fav:"+id);click("fav:"+id);
 search("no-such-script-8812");expect(find("main .empty"),"Empty results");
 search("");expect(find("main [data-script]"),"Search cleared");
 click("page:Code Editor");
 const editor=find("aside textarea");
 editor.value="// unsaved preview draft";
 editor.dispatchEvent(new Event("input"));
 click("page:Useful links");
 expect(find(".resourceCard"),"Resource cards");
 click("page:Code Editor");
 expect(find("aside textarea").value==="// unsaved preview draft","Cached draft");
 click("page:Community");
 search("no-such-script-8812");expect(find(".empty")&&!find(".spotlight"),"Community search");
 search("");expect(find(".cards [data-script]"),"Community catalog");
 click("page:Settings");click("setting:tab-1");
 expect(find(".prefbody").textContent.includes("Watched"),"Folder settings");
 return true;
 })()`);
      console.log("Preview smoke checks passed");
      clearTimeout(timeout);
      app.exit(0);
    } catch (error) {
      console.error(error);
      app.exit(1);
    }
  });
});
require("./main");
