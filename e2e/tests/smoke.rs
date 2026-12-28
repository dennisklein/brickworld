//! The page starts in a browser. These tests need `dist/` and a browser: see `src/lib.rs`.

use e2e::{BASE_PATH, Page, dist, serve};

#[test]
fn gen_01_the_page_starts_with_webgl_2_below_the_path_of_github_pages() {
    let url = serve(dist());
    assert!(url.ends_with(BASE_PATH));
    let mut page = Page::open(&url);
    page.wait_for_game();
    assert_eq!(page.root_attribute("data-backend").as_deref(), Some("webgl2"));
    // The frame loop runs.
    page.wait_for("Number(document.documentElement.dataset.frames) > 30", 30);
}

#[test]
fn gen_02_the_release_page_has_no_fixture_brick() {
    let url = serve(dist());
    // The address parameters of dev mode do nothing in the release build.
    let mut page = Page::open(&format!("{url}?fixtures&flat"));
    page.wait_for_game();
    page.wait_for("document.documentElement.dataset.bricks", 30);
    assert_eq!(page.root_attribute("data-bricks").as_deref(), Some("0"));
    assert_eq!(page.root_attribute("data-pack-bricks").as_deref(), Some("80"));

    let mut programs = 0;
    for entry in std::fs::read_dir(dist()).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "wasm") {
            let bytes = std::fs::read(&path).unwrap();
            let fixture = b"fixture:";
            assert!(
                !bytes.windows(fixture.len()).any(|part| part == fixture),
                "{}",
                path.display()
            );
            programs += 1;
        }
    }
    assert_eq!(programs, 1, "dist/ has one WebAssembly file");
}

#[test]
fn the_build_has_the_status_page_and_the_folder_of_the_brick_pack() {
    let dist = dist();
    let status = std::fs::read_to_string(dist.join("status.html")).unwrap();
    assert!(status.contains("Brickgame feature status") && status.contains("id=\"SNP-05\""));
    assert!(dist.join("pack").is_dir());
}
