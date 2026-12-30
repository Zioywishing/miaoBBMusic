"""Exercise a TS-only search extension in a scratch checkout and a real LIM screen."""
import difflib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
EXTRA = """
  {
    rail:'search.quickClips',key:'quickClips',label:'短片',
    options:[['all','不限'],['hits','短片热播'],['fresh','短片最新'],['chat','短片弹幕'],['saved','短片收藏']],
    request:(v)=>({duration:1,order:v==='hits'?'click':v==='fresh'?'pubdate':v==='chat'?'dm':'stow'}),
  },"""
PROBE = r"""
#[test]
fn search_rail_contract_probe() {
    let mut b=Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(372.,920.,1.);
    b.settled();
    b.app.navigate(&mut b.engine,Route::new("search",json!({"query":"现场","tab":"video","filterOpen":true})),false);
    b.settled();
    let original=b.app.tab_cache.key(&b.app.screen.route).unwrap();
    let choose=|b:&mut Bench,test:fn(&Value)->bool|{
        let node=b.app.scene.order.iter().find(|id|
            matches!(b.app.scene.actions.get(id),Some(Action::Replace(r)) if r.name=="search"&&test(&r.params))
        ).copied().expect("visible choice");
        let rect=b.app.scene.bounds(&mut b.engine,node).unwrap();
        let pt=rect.center();
        assert!((0.0..372.).contains(&pt.x)&&(0.0..920.).contains(&pt.y));
        println!("hit {:?}",rect);
        b.tap(pt.x,pt.y);
        b.settled();
    };
    assert!(b.app.scene.lanes.contains_key("search.quickClips"));
    choose(&mut b,|p|p["quickClips"]=="hits");
    assert_eq!(b.app.screen.param("quickClips"),"hits");
    let selected=b.app.tab_cache.key(&b.app.screen.route).unwrap();
    assert_ne!(selected,original);
    let request=|b:&Bench|{
        let params=crate::search_ui::search_projection(&b.app.screen.route.params);
        let plan:Value=b.app.scene.script.program().discovery(&json!({
         "type":"search","params":params,"hasQuery":true,"hasSuggest":false,"link":false,"showHistory":true,"showDiscovery":true})).unwrap();
        assert_eq!(plan["method"],"videos");
        println!("binding payload {:?}",plan["payload"]);
        plan["payload"].clone()
    };
    assert_eq!(request(&b),json!({"order":"click","duration":1}));
    b.app.navigate(&mut b.engine,Route::root("settings"),false);
    b.settled();
    assert!(!b.app.scene.lanes.contains_key("search.quickClips"));
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(b.app.tab_cache.key(&b.app.screen.route).unwrap(),selected);
    assert_eq!(request(&b),json!({"order":"click","duration":1}));
    // The bottom right control is the actual reset, not another sort choice.
    let reset=b.app.scene.order.iter().rev().find(|id|
        matches!(b.app.scene.actions.get(id),Some(Action::Replace(r)) if r.name=="search"&&r.params["quickClips"].is_null()&&r.params["tab"]=="video")
    ).copied().unwrap();
    let rect=b.app.scene.bounds(&mut b.engine,reset).unwrap();
    println!("reset {:?}",rect);
    let pt=rect.center();
    b.tap(pt.x,pt.y);
    b.settled();
    assert_eq!(request(&b),json!({}));
    assert_eq!(b.app.tab_cache.key(&b.app.screen.route).unwrap(),original);
}
"""


def run():
    with tempfile.TemporaryDirectory(prefix="search-rail-") as directory:
        dest = Path(directory)
        for path in ("app", "src"):
            shutil.copytree(ROOT / path, dest / path)
        for path in ("assets","lim","extensions","tests","node_modules","package.json","tsconfig.json","bun.lock","examples","Cargo.toml","build.rs"):
            (dest/path).symlink_to(ROOT/path)
        shutil.copyfile(ROOT/"Cargo.lock",dest/"Cargo.lock")
        with (dest/"src/app/tests.rs").open("a") as test:
            test.write(PROBE)
        component = dest/"app/pages/Search/components/SearchFilters.ts"
        previous = component.read_text()
        anchor = "export const videos: Filter[] = ["
        assert previous.count(anchor) == 1
        updated = previous.replace(anchor,anchor+EXTRA)
        component.write_text(updated)
        print("".join(difflib.unified_diff(previous.splitlines(True), updated.splitlines(True),fromfile="SearchFilters.ts",tofile="SearchFilters.ts")),flush=True)
        subprocess.run(["bun","run","typecheck"],cwd=dest,check=True)
        env={**os.environ,"CARGO_TARGET_DIR":str(ROOT/"target")}
        subprocess.run(["cargo","+1.95.0","test","--locked","--features","fixtures","--lib","--","--exact","app::tests::search_rail_contract_probe","--nocapture"],cwd=dest,env=env,check=True)


if __name__=="__main__":
    run()
