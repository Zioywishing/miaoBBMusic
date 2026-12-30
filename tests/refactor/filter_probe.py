"""Build TS-only search, panel order and autoplay changes against unchanged native code."""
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


PANEL_PROBE=r"""
#[test]
fn panel_contract_probe() {
    let mut b=Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1138.,711.,1.);
    b.settled();
    b.app.cancel_requests();
    b.app.screen = Screen::new(Route::new("detail",json!({"videoId":"BV1test"})));
    assert!(b.app.page_event("select",false));
    b.app.screen.stale=false;
    b.app.screen.edit().blocks.push(Block::Hero(crate::model::Card {
        title:"测试".into(),meta:String::new(),cover:String::new(),badge:String::new(),action:Action::None
    }));
    b.app.screen.edit().extra=json!({"detail":{"bvid":"BV1test","aid":42,"parts":[{"id":"1"},{"id":"2"}]},
        "comments":{"items":[],"isEnd":true,"total":0,"oidStr":"42"},"supplemented":true});
    b.app.invalidate();
    b.draw();
    let button=|b:&mut Bench,key:&str|{
        let id=b.app.scene.actions.iter().find_map(|(&node,a)|{
          matches!(a,Action::Run("watch.tab",p) if p["tab"]==key).then_some(node)
        }).unwrap();
        b.app.scene.bounds(&mut b.engine,id).unwrap().center()
    };
    let comments=button(&mut b,"comments");
    assert!(b.app.scene.lanes.contains_key("watch-side-queue"));
    b.tap(comments.x,comments.y);
    b.draw();
    assert_eq!(b.app.screen.param("watchSide"),"comments");
    assert!(b.app.scene.lanes.contains_key("watch-side-comments"));
    let queue=button(&mut b,"queue");
    println!("New queue panel {:?}, comments {:?}",queue,comments);
    assert!(queue.x<comments.x);
    b.tap(queue.x,queue.y);
    b.draw();
    assert_eq!(b.app.screen.param("watchSide"),"queue");
    assert!(b.app.scene.lanes.contains_key("watch-side-queue"));
}
"""

QUEUE_PROBE=r"""
#[tokio::test]
async fn autoplay_contract_probe() {
    let (_dir,host)=fixture(json!({"enablePlayQueue":true,"autoPlayNext":true})).await;
    let mut q=Queue::new(host,Handle::current());
    until(&mut q, |q| q.view.ready).await;
    q.enqueue(vec![row(1),row(2)],false);
    q.begin(&action(1));
    q.ended();
    assert!(q.countdown.is_none());
    assert_eq!(q.take_action(),Some(action(2)));
    q.ended();
    assert!(q.take_action().is_none());
    println!("queued video advanced immediately once");
}
"""


def change(dest,path,anchor,replace):
    component=dest/path
    previous=component.read_text()
    assert previous.count(anchor)==1
    updated=previous.replace(anchor,replace)
    component.write_text(updated)
    print("".join(difflib.unified_diff(previous.splitlines(True),updated.splitlines(True),
                                     fromfile=path,tofile=path)),flush=True)


def run():
    with tempfile.TemporaryDirectory(prefix="search-rail-") as directory:
        dest = Path(directory)
        for path in ("app", "src"):
            shutil.copytree(ROOT / path, dest / path)
        for path in ("assets","lim","extensions","tests","node_modules","package.json","tsconfig.json","bun.lock","examples","Cargo.toml","build.rs"):
            (dest/path).symlink_to(ROOT/path)
        shutil.copyfile(ROOT/"Cargo.lock",dest/"Cargo.lock")
        with (dest/"src/app/tests.rs").open("a") as test:
            test.write(PROBE+PANEL_PROBE)
        with (dest/"src/queue/tests.rs").open("a") as test:
            test.write(QUEUE_PROBE)
        anchor = "export const videos: Filter[] = ["
        change(dest,"app/pages/Search/components/SearchFilters.ts",anchor,anchor+EXTRA)
        anchor = "const active = tabs.find("
        change(dest,"app/features/playback/watch.ts",anchor,
               "tabs.sort((a,b)=>Number(b.id==='queue')-Number(a.id==='queue'));\n  "+anchor)
        anchor="if (automatic && this.playing && this.playing.videoId !== target.videoId)"
        change(dest,"app/stores/queue/index.ts",anchor,anchor.replace("automatic &&","automatic && !p.enabled &&"))
        subprocess.run(["bun","run","typecheck"],cwd=dest,check=True)
        # An isolated probe can wait for another checkout behind Cargo's
        # target lock. Distinguish the probe bundle from that checkout even
        # when its edited sources have older timestamps than the lock holder.
        env={**os.environ,"CARGO_TARGET_DIR":str(ROOT/"target"),
             "LIM_GIT_SHA":"filter-probe-"+dest.name}
        result=subprocess.run(["cargo","+1.95.0","test","--locked","--features","fixtures","--lib","--","contract_probe","--nocapture","--test-threads=1"],
                              cwd=dest,env=env,text=True,stdout=subprocess.PIPE)
        print(result.stdout)
        result.check_returncode()
        assert "3 passed; 0 failed;" in result.stdout


if __name__=="__main__":
    run()
