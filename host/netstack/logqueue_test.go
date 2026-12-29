// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"fmt"
	"log"
	"strings"
	"testing"
	"time"
)

// busyDisk takes no line until it is let go.
type busyDisk struct {
	let chan struct{}
	bytes.Buffer
}

func (d *busyDisk) Write(line []byte) (int, error) { <-d.let; return d.Buffer.Write(line) }

func TestTheNetworkDoesNotWaitForItsLog(t *testing.T) {
	disk := &busyDisk{let: make(chan struct{})}
	queue := newLogQueue(disk)
	defer log.SetOutput(log.Writer())
	log.SetOutput(queue)
	n, err := NewNetstack(nil)
	if err != nil {
		t.Fatal(err)
	}
	answered := make(chan struct{})
	go func() {
		for range 2000 { // more than the queue holds
			n.SetUpstream(nil)
		}
		close(answered)
	}()
	select {
	case <-answered:
	case <-time.After(5 * time.Second):
		t.Fatal("a change of the proxy waits for the disk")
	}
	close(disk.let)
	queue.End()
	if text := disk.String(); !strings.Contains(text, "upstream: direct") || !strings.Contains(text, "lines lost") {
		t.Fatalf("the log says %.200q", text)
	}
}

func TestTheLogIsWholeAtTheEnd(t *testing.T) {
	var file bytes.Buffer
	queue := newLogQueue(&file)
	for i := range 100 {
		fmt.Fprintf(queue, "line %d\n", i)
	}
	queue.End()
	if lines := strings.Count(file.String(), "\n"); lines != 100 || !strings.HasSuffix(file.String(), "line 99\n") {
		t.Fatalf("%d lines", lines)
	}
}
