// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"encoding/json"
	"math"
	"regexp"
	"strconv"
	"strings"
	"time"
	"unicode"
)

// What sites can see of a proxy's exit (ADR 0052). Each fact is asked for through the proxy and is left out when nobody
// tells it: a check never fails for one.

// systemNext is how long one service is waited for before the next is asked too.
const systemNext = 2500 * time.Millisecond

type exitFacts struct {
	Country  string `json:"country,omitempty"`
	City     string `json:"city,omitempty"`
	TimeZone string `json:"time_zone,omitempty"`
	// Location is the middle of the city.
	Location *exitLocation `json:"location,omitempty"`
	// Network is the number and the name of the network the exit belongs to.
	Network string `json:"network,omitempty"`
	// System is "linux" (Android too), "windows" or "apple".
	System string `json:"system,omitempty"`
}

type exitLocation struct {
	Latitude  float64 `json:"latitude"`
	Longitude float64 `json:"longitude"`
}

// exitPlace is what the service for places knows about the address it was asked from.
type exitPlace struct {
	exit string
	exitFacts
}

// add takes over the place of the exit. When it was asked from another address, there are several, and the place is
// not the one of the address shown.
func (r *checkResult) add(place exitPlace) {
	if place.exit == "" {
		return
	}
	if r.ExitIP != "" && r.ExitIP != place.exit {
		r.SeveralExits = true
		return
	}
	country := r.Country
	r.ExitIP, r.exitFacts = place.exit, place.exitFacts
	if r.Country == "" {
		r.Country = country
	}
}

var timeZoneName = regexp.MustCompile(`^[A-Za-z]+(?:/[A-Za-z0-9_+-]+){1,2}$`)

func (u *Upstream) checkPlace(ctx context.Context, targets checkTargets) exitPlace {
	if targets.place == "" {
		return exitPlace{}
	}
	ctx, cancel := context.WithTimeout(ctx, checkStep)
	defer cancel()
	body, _, err := u.ask(ctx, targets.place, targets.roots)
	if err != nil {
		return exitPlace{}
	}
	return readPlace(body)
}

func readPlace(body string) exitPlace {
	var answer struct {
		IP       string `json:"ip"`
		City     string `json:"city"`
		Country  string `json:"country"`
		Loc      string `json:"loc"`
		Org      string `json:"org"`
		Timezone string `json:"timezone"`
	}
	if json.Unmarshal([]byte(body), &answer) != nil {
		return exitPlace{}
	}
	place := exitPlace{exit: exitAddress(answer.IP)}
	place.Country = countryCode(answer.Country)
	place.City, place.Network = shortText(answer.City), shortText(answer.Org)
	place.Location = readLocation(answer.Loc)
	if len(answer.Timezone) <= 64 && timeZoneName.MatchString(answer.Timezone) {
		place.TimeZone = answer.Timezone
	}
	return place
}

// readLocation reads `52.3740,4.8897`.
func readLocation(text string) *exitLocation {
	latitude, longitude, _ := strings.Cut(text, ",")
	north, err := strconv.ParseFloat(latitude, 64)
	if err != nil || !(math.Abs(north) <= 90) {
		return nil
	}
	east, err := strconv.ParseFloat(longitude, 64)
	if err != nil || !(math.Abs(east) <= 180) {
		return nil
	}
	return &exitLocation{north, east}
}

// shortText is a name that can be shown in one line, or nothing.
func shortText(text string) string {
	text = strings.TrimSpace(text)
	if len([]rune(text)) > 100 || strings.ContainsFunc(text, unicode.IsControl) {
		return ""
	}
	return text
}

// checkSystem asks the services that show a caller its handshake, the next one when those before stay silent.
func (u *Upstream) checkSystem(ctx context.Context, targets checkTargets) string {
	ctx, cancel := context.WithTimeout(ctx, checkStep)
	defer cancel()
	told := make(chan string, len(targets.system))
	waiting := 0
	for left := targets.system; ; {
		if len(left) > 0 {
			address := left[0]
			left = left[1:]
			waiting++
			go func() {
				body, _, err := u.ask(ctx, address, targets.roots)
				if err != nil {
					body = ""
				}
				told <- readSystem(body)
			}()
		} else if waiting == 0 {
			return ""
		}
		patience := time.NewTimer(systemNext)
		if len(left) == 0 {
			patience.Stop()
		}
		select {
		case system := <-told:
			waiting--
			if system != "" {
				return system
			}
		case <-patience.C:
		case <-ctx.Done():
			return ""
		}
	}
}

// readSystem tells the family of a system from the SYN a service shows: its options as names (tls.peet.ws) or as
// letters with their values, `M1240,N,W8,N,N,S,` (tcpip.incolumitas.com).
func readSystem(body string) string {
	var answer struct {
		TCPIP struct {
			SYN struct {
				TTL     int      `json:"ttl"`
				Options []string `json:"options"`
			} `json:"tcp_syn"`
		} `json:"tcpip"`
		FP struct {
			TTL     int    `json:"ip_ttl"`
			Options string `json:"tcp_options"`
		} `json:"fp"`
	}
	if json.Unmarshal([]byte(body), &answer) != nil {
		return ""
	}
	if syn := answer.TCPIP.SYN; len(syn.Options) > 0 {
		return systemFamily(syn.TTL, syn.Options)
	}
	names := map[byte]string{'M': "mss", 'N': "nop", 'W': "wscale", 'S': "sackOK"}
	var options []string
	for _, option := range strings.Split(answer.FP.Options, ",") {
		if option != "" {
			options = append(options, names[option[0]])
		}
	}
	return systemFamily(answer.FP.TTL, options)
}

// systemFamily: the order of the options names the family. Windows and Apple share the beginning; there the time to
// live decides, which begins at 128 with Windows and at 64 with the others.
func systemFamily(ttl int, options []string) string {
	order := strings.Join(options, ",") + ","
	switch {
	case strings.HasPrefix(order, "mss,sackOK,"):
		return "linux"
	case !strings.HasPrefix(order, "mss,nop,wscale,"):
		return ""
	case ttl > 64:
		return "windows"
	default:
		return "apple"
	}
}
