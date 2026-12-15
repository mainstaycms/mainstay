<?php

namespace Mainstay\Tests\Fixtures\Required;

use Mainstay\Content\Document;
use Mainstay\Content\PublicRead;
use Mainstay\Content\Taxonomy;
use Mainstay\Fields\RichText;

#[PublicRead]
class Shade extends Taxonomy
{
    #[RichText]
    public Document $gloss;
}
