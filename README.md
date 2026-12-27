# mtikctl

A CLI for managing RouterOS configurations as files, connecting to remote devices via SSH. Great if you'd like to track your network configs in git or generate them programatically, while being able to preview changes and apply them more "safely".

## Example

Get a router's config:

```sh
$ mtikctl get full admin@router01 -o router01.rsc
$ head router01.rsc
# 2026-12-27 04:37:04 by RouterOS 7.25.3
# system id = MOjeDdVlQLK
#
/interface ethernet
set [ find default-name=ether1 ] disable-running-check=no
/ip address
add address=192.168.249.3/24 interface=ether1 network=192.168.249.0
/ip dhcp-client
add interface=ether1 name=client1
/user ssh-keys
```

Edit it, and diff it against what's running live:

```sh
$ sed -i 's/ether1/ether2/g' router01.rsc
$ mtikctl diff full admin@router01 -f router01.rsc
--- live
+++ local
@@ -1,12 +1,12 @@
-# 2026-12-27 05:00:28 by RouterOS 7.25.3
+# 2026-12-27 04:37:04 by RouterOS 7.25.3
 # system id = MOjeDdVlQLK
 #
 /interface ethernet
-set [ find default-name=ether1 ] disable-running-check=no
+set [ find default-name=ether2 ] disable-running-check=no
 /ip address
-add address=192.168.249.3/24 interface=ether1 network=192.168.249.0
+add address=192.168.249.3/24 interface=ether2 network=192.168.249.0
 /ip dhcp-client
-add interface=ether1 name=client1
+add interface=ether2 name=client1
 /user ssh-keys
```


You can also export or compare a menu and submenus:

```sh
mtikctl diff ip/address admin@router01 -f router01.rsc
--- live
+++ local
@@ -1,5 +1,5 @@
-# 2026-12-27 19:20:32 by RouterOS 7.25.3
+# 2026-12-27 04:37:04 by RouterOS 7.25.3
 # system id = MOjeDdVlQLK
 #
 /ip address
-add address=192.168.249.3/24 interface=ether1 network=192.168.249.0
+add address=192.168.249.3/24 interface=ether2 network=192.168.249.0
```
