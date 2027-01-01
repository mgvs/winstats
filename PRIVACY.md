# winstats privacy policy

Effective date: 1 January 2027

This policy covers **winstats** (the Windows taskbar application) and **winstats-agent** (the optional agent for
Windows, Linux and macOS), published by Oleksandr Zhabotynskyi at <https://github.com/mgvs/winstats>.

## In short

- The developer receives no data from winstats or the agent. There are no accounts, telemetry, analytics,
  advertising or crash reports, and no server run by the developer.
- Settings, access tokens and history stay in files on your own computers.
- Metrics go from one machine to another only when you set that up, directly between the two machines.
- That connection is **not encrypted**. Use it on a network you trust, or through a VPN or an SSH tunnel.
- A few features contact public services (GitHub, DNS resolvers, the ping host). They are listed below.

## What is stored on your computer

winstats keeps its files in `%APPDATA%\winstats`:

| File | Contents |
|---|---|
| `config.toml` | your settings, including the names of network adapters and the models of disks you hid, ping hosts and your own DNS servers; for each remote machine its identifier, name, address, label and **access token**; for sharing, this machine's random identifier, the name it announces and its token |
| `winstats.log` | events and errors with their time; they can include the addresses of machines that connected to this one, names of adapters and remote machines, ping hosts and DNS servers |
| `battery_history.csv`, `sleep_log.txt`, `last_on_battery.txt` | battery level and power draw over time (up to 7 days), the last 30 standby periods on battery, the last draw on battery |
| `power_model.txt`, `power_log.csv` and its older copies | power readings used to estimate consumption, with their time, screen brightness, identifiers, position and average picture brightness of the built-in displays, and whether the session is a remote one |

Tokens are stored as plain text, protected only by the permissions of your user account. *Start with Windows* adds an
entry to the `Run` key of your user in the registry. `winstats --diag` writes a report about the machine to a file
when you run it; it is not sent anywhere.

winstats-agent keeps `agent.toml` (a random identifier, an optional name, the port and other settings, and the access
token) and, on machines with a battery, `battery_history.csv` (up to about two weeks on disk) in the folder of its
config: `%APPDATA%\winstats-agent` on Windows, `/etc/winstats-agent` or `~/.config/winstats-agent` on Linux,
`~/.config/winstats-agent` on macOS. Its messages, which include the addresses of machines that connect, go to the
system journal on Linux (`/var/log/winstats-agent.log` without systemd) and to `~/Library/Logs/winstats-agent.log` on macOS.

**Screen brightness sampling.** On a PC with a battery or energy meters, winstats estimates how much power the built-in
display uses. For that it regularly takes a copy of the picture on that display, scaled down to 32 by 20 pixels, works
out one average brightness value and discards the copy. Only that value is stored, in `power_log.csv`. The picture is
never saved or sent, and nothing is sampled in a Remote Desktop session.

Everything else the widgets and popups show, such as running processes, is read from the operating system, kept in
memory and not written to these files.

## What is sent between your machines

This happens only after you turn on *Share this machine on the network*, run winstats-agent, or connect to such a
machine. Both are off or absent by default.

**Announcements.** A machine that shares its metrics broadcasts a small message on the local network every 2 seconds:
its random identifier, name, operating system, processor architecture, port, program version, and current CPU and
memory load. Any device on that network can receive it. The agent can be told not to announce itself
(`multicast = false` in `agent.toml`).

**Metrics.** The winstats that connects sends its version, the access token and the time of the newest battery
reading it has. The machine it connects to then sends, for as long as the connection lasts:

- its identifier, name, operating system, hardware and driver details, including the serial numbers of disks and the
  MAC addresses of network adapters;
- CPU, memory, network, disk and GPU load, temperatures, fans, power, and battery state and history;
- while a popup for that machine is open: the names, process IDs and resource use of the busiest processes, drive
  names and free space, IP addresses, and the names of Wi-Fi networks it is joined to.

winstats uses this to draw the widgets and popups of that machine. Apart from the connection settings and the log
entries described above, it keeps the received data in memory only.

**Security.** The connection is plain TCP without encryption, and the access token is sent as plain text. Someone who
can observe the network traffic can read both. If no token is set, anyone who can reach the port can read the
metrics. The agent's install scripts set a random token by default; for *Share this machine* you set `share_token` in
the config yourself. Do not open the port to the internet; use a VPN or an SSH tunnel to reach machines elsewhere.

## Connections to public services

Like any internet connection, these show your IP address to the service contacted. None of them carries your metrics,
names, identifiers or tokens.

| When | Service | What is sent |
|---|---|---|
| 20 seconds after each start, and when you choose *Check for updates* | GitHub (`api.github.com`) | a request for the latest release, with the winstats version |
| while the network popup of this PC is open | the ping host, Cloudflare's `1.1.1.1` by default, and a second one if you set it | ping packets or a connection attempt to measure latency; if the host does not answer, your DNS servers and router are tried instead. Clear the host in the popup (`ping_host = ""`) to turn this off |
| while the DNS list in that popup is open | your DNS server, Cloudflare, Google, Quad9, AdGuard, OpenDNS and your own custom server | test queries for `example.com` to measure response times, and one to a reserved address (`192.0.2.1`) to detect intercepted DNS |
| when you run the agent's install script | GitHub | a download of the script and the agent |

If you choose one of those DNS providers for your network adapter, Windows sends its DNS queries to that provider from
then on. Links in the menu and the About window open in your browser. These services handle requests under their own
privacy policies.

## Sharing with third parties

Nothing is sold, and nothing is shared with third parties beyond the connections listed above.

## Your choices and deleting data

- Turn off *Share this machine on the network* and *Discover agents on the network* under *Remote machines*, or stop
  the agent, and the exchange between machines stops.
- *Forget* in a machine's submenu removes its identifier, name, address and token from the config.
- To delete everything winstats stored, exit it and delete `%APPDATA%\winstats`. Uninstalling the program does not
  delete this folder. For the agent, uninstall it and delete its config folder.

The developer holds no data about you, so there is nothing to request, correct or delete on the developer's side. If
you write an issue or an email, what you put in it is used only to answer you; issues on GitHub are public.

## Changes and contact

Changes to this policy are published on this page, with a new effective date;
[the history of this file](https://github.com/mgvs/winstats/commits/main/PRIVACY.md) shows every version.

Questions: Oleksandr Zhabotynskyi, <alexlp@mgvs.org>, or
[GitHub issues](https://github.com/mgvs/winstats/issues).
