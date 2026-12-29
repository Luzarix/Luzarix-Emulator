# 0053 — The time zone and the first place of a device follow its way to the internet (luz-config 1.4)

- Status: accepted
- Date: 2026-12-28

## Context

A device on Wi-Fi had no time zone: Android showed GMT, and since the home screen has a clock (ADR 0051), everybody sees a wrong one. With a mobile network the
operator tells the time zone, as to every phone. A device behind a proxy in Helsinki had a clock of GMT and a place in the country of this computer's time zone, which tells
where its user is. The check of a proxy knows the time zone and the place of its exit since [ADR 0052](0052-what-sites-see-of-a-proxy.md).

## Decision

- **`time_zone` in `luz-config`**, an IANA name. Absent, the device has that of the place it goes online from:

  | Network | Time zone |
  |---|---|
  | Mobile | that of the operator's country, told by the network (NITZ); a chosen one is told by the network as well |
  | Wi-Fi with a proxy of the list | that of the exit the last check found |
  | Wi-Fi with a proxy nobody checked, or one with its address in the configuration | none is given: Android keeps the one it has, GMT at first |
  | Wi-Fi without a proxy, no network | that of this computer |

- **At a start, once.** The service writes it into `device.json`, the runtime gives it to Android through the agent after the boot when it differs from the one given last. A time
  zone a person sets on the device stays.
- **The first place** of a device on Wi-Fi is a few kilometres around the city of the exit. A device that was somewhere already stays there: people set places by hand and scripts do. With a mobile network it is
  still a city of the operator's country.
- The light sensor goes by the hour of the same time zone.
- A disk that is prepared for an image (ADR 0029) has `Etc/UTC`: it goes into devices with any network.
- Windows' own ICU knows the names and the one of this computer. Android takes a name it does not know for GMT without a word, so the service refuses it.

## Not in it

- **A running device** keeps its time zone when its proxy moves or is replaced; it gets the new one at the next start. A
  suspended one goes on where it was and gets it then.
- **The language** stays the person's choice: many people have another one than the country they are in.
- This is no disguise (ADR 0009): a phone has the time of the place it is in, and the clock on its screen is right.
