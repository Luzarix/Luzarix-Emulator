// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"fmt"
	"io"
	"sync/atomic"
	"time"
)

// logQueue writes the log beside the work. The log is a file, and on a disk that is busy (a device next to this one
// saves its memory) one line may take seconds: neither the network nor an answer to the runtime waits for it.
type logQueue struct {
	lines   chan []byte // nil: the end
	lost    atomic.Uint64
	written chan struct{}
}

func newLogQueue(to io.Writer) *logQueue {
	q := &logQueue{lines: make(chan []byte, 1024), written: make(chan struct{})}
	go func() {
		defer close(q.written)
		for line := range q.lines {
			if lost := q.lost.Swap(0); lost > 0 {
				fmt.Fprintf(to, "lines lost before this one: %d\n", lost)
			}
			if line == nil {
				return
			}
			_, _ = to.Write(line)
		}
	}()
	return q
}

// Write takes a line, or drops it when the disk is that far behind.
func (q *logQueue) Write(line []byte) (int, error) {
	select {
	case q.lines <- bytes.Clone(line):
	default:
		q.lost.Add(1)
	}
	return len(line), nil
}

// End writes what is left, for a second at most.
func (q *logQueue) End() {
	limit := time.After(time.Second)
	select {
	case q.lines <- nil:
	case <-limit:
		return
	}
	select {
	case <-q.written:
	case <-limit:
	}
}
