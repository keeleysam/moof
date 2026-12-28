// Keeps this folder out of what `go get` downloads: a folder with a go.mod is not part of the module above it.
module github.com/keeleysam/moof/tools

go 1.26.0

tool github.com/ncruces/wasm2go

require (
	github.com/ncruces/wasm2go v0.5.0 // indirect
	golang.org/x/tools v0.52.0 // indirect
)
