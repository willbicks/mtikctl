use mtikctl::routeros::config::Config;
use test_case::test_case;

#[test_case(include_str!("testdata/example-access-point-7.16.2-vlan.rsc"); "vlan")]
#[test_case(include_str!("testdata/example-edge-router-7.14.1-upnp.rsc"); "upnp")]
#[test_case(include_str!("testdata/example-gateway-7.19.3-dual-wan.rsc"); "dual_wan")]
#[test_case(include_str!("testdata/example-managed-ap-7.18.2-capsman.rsc"); "capsman")]
#[test_case(include_str!("testdata/example-redundant-router-7.12.1-vrrp.rsc"); "vrrp")]
#[test_case(include_str!("testdata/example-vpn-router-7.15-wireguard.rsc"); "wireguard")]
fn example_export_parse_and_round_trip(input: &str) {
    let config = Config::parse(input).unwrap();
    for (path, rows) in config.menus {
        for row in rows {
            let command = row.to_command(&path);
            let rendered = Config::parse(&command.to_string()).unwrap();
            assert_eq!(rendered.menus[&path][0].to_command(&path), command);
        }
    }
}
