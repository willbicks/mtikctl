use mtikctl::routeros::{
    menu::{MenuPath, MenuResourceKind as MenuKind},
    ssh::Connection,
};

#[tokio::test]
#[ignore = "requires a RouterOS 7 CHR with SSH access"]
async fn inspect_menu_kinds_chr() {
    let target = std::env::var("MTIKCTL_CHR_TARGET").expect("set MTIKCTL_CHR_TARGET");
    let connection = Connection::connect(&target).await.unwrap();

    for (path, expected) in [
        ("/system/identity", Some(MenuKind::Singleton)),
        ("/system/resource", Some(MenuKind::Singleton)),
        ("/interface/ethernet", Some(MenuKind::Collection)),
        ("/ip/firewall/address-list", Some(MenuKind::Collection)),
        ("/ip/firewall/connection", Some(MenuKind::Collection)),
        ("/ip/firewall/filter", Some(MenuKind::OrderedCollection)),
        ("/ip/firewall/nat", Some(MenuKind::OrderedCollection)),
        ("/ip/firewall", None),
    ] {
        let path: MenuPath = path.parse().unwrap();
        let result = connection
            .inspect(&path)
            .await
            .unwrap_or_else(|error| panic!("failed to inspect {path}: {error}"));
        assert_eq!(result.menu_kind(), expected, "unexpected kind for {path}");
    }
}
