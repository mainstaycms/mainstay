package main

import (
	laravel "go.laravel.com"

	"mainstay/bootstrap"
)

func main() {
	laravel.Run(bootstrap.Options())
}
