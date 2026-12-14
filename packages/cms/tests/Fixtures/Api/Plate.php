<?php

namespace Mainstay\Tests\Fixtures\Api;

use Mainstay\Content\Entry;
use Mainstay\Content\Media;
use Mainstay\Content\PublicRead;
use Mainstay\Fields\Blocks;
use Mainstay\Fields\File;
use Mainstay\Fields\Text;
use Mainstay\Site\Route;
use Mainstay\Tests\Fixtures\Blocks\Figure;

/* A public entry holding a document, and images in blocks of its content. */
#[PublicRead]
#[Route('/plates/{slug}')]
#[Blocks([Figure::class])]
class Plate extends Entry
{
    #[Text(required: true)]
    public string $slug;

    #[File]
    public ?Media $leaflet;
}
