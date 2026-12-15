<?php

namespace Mainstay\Tests\Fixtures\Required;

use Mainstay\Content\Document;
use Mainstay\Content\GlobalSet;
use Mainstay\Content\PublicRead;
use Mainstay\Fields\RichText;

#[PublicRead]
class Imprint extends GlobalSet
{
    #[RichText]
    public Document $notice;
}
