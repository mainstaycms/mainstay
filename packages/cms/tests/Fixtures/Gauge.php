<?php

namespace Mainstay\Tests\Fixtures;

use Mainstay\Content\Entry;
use Mainstay\Fields\Number;
use Mainstay\Fields\Text;

/* A shared double, a translated one, and one between bounds. */
class Gauge extends Entry
{
    #[Text]
    public string $title;

    #[Number]
    public ?float $reading;

    #[Number(localized: true)]
    public ?float $local;

    #[Number(min: -1.5, max: 0.30000000000000004)]
    public ?float $bounded;
}
