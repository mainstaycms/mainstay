<?php

namespace Mainstay\Tests\Fixtures\Required;

use Mainstay\Content\Document;
use Mainstay\Content\Entry;
use Mainstay\Content\PublicRead;
use Mainstay\Fields\Internal;
use Mainstay\Fields\Relation;
use Mainstay\Fields\RichText;
use Mainstay\Fields\Terms;
use Mainstay\Fields\Text;
use Mainstay\Site\Route;

/* Rich text whose property cannot hold null, in every place the API reads
   one: a routed entry, the entry it embeds, its terms, and a note only its
   editors see. */
#[PublicRead]
#[Route('/ledes/{slug}')]
class Lede extends Entry
{
    #[Text(required: true, localized: true)]
    public string $slug;

    #[RichText]
    public Document $lede;

    #[Internal]
    #[RichText]
    public Document $memo;

    #[Relation(to: Lede::class)]
    public ?Lede $source;

    #[Terms(of: Shade::class)]
    public array $shades;
}
