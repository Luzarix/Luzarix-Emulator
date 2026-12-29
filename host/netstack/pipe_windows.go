// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"fmt"
	"net"

	"github.com/Microsoft/go-winio"
	"golang.org/x/sys/windows"
)

// listenPipe: the frame pipe in message mode, open to the current user only (as the runtime's other pipes).
func listenPipe(name string) (net.Listener, error) {
	token := windows.GetCurrentProcessToken()
	user, err := token.GetTokenUser()
	if err != nil {
		return nil, err
	}
	return winio.ListenPipe(name, &winio.PipeConfig{
		SecurityDescriptor: fmt.Sprintf("D:P(A;;GA;;;%s)", user.User.Sid.String()),
		MessageMode:        true,
		InputBufferSize:    1 << 20,
		OutputBufferSize:   1 << 20,
	})
}
