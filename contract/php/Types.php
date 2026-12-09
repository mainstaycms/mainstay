<?php

/* The types of ../fixtures/seed.json. Every entry type's title is localized without saying so; a global has none. */

namespace Contract;

use Carbon\CarbonImmutable;
use Mainstay\Content\Entry;
use Mainstay\Content\GlobalSet;
use Mainstay\Content\PublicRead;
use Mainstay\Fields\Boolean;
use Mainstay\Fields\Date;
use Mainstay\Fields\Internal;
use Mainstay\Fields\Number;
use Mainstay\Fields\Select;
use Mainstay\Fields\Text;
use Mainstay\Fields\Textarea;

#[PublicRead]
class Article extends Entry
{
    #[Text(required: true, localized: true)]
    public string $slug;

    #[Text(localized: true)]
    public ?string $blurb;

    #[Textarea(localized: true)]
    public ?string $body;

    #[Number]
    public int $views;

    #[Number]
    public ?float $rating;

    #[Boolean]
    public bool $featured;

    #[Boolean]
    public ?bool $reviewed;

    #[Date(localized: true)]
    public ?CarbonImmutable $publishedOn;

    #[Date(time: true)]
    public ?CarbonImmutable $publishedAt;

    #[Select(options: ['draft', 'live', 'archived'])]
    public string $status;
}

#[PublicRead]
class BlogPost extends Entry
{
    #[Text(required: true)]
    public string $slug;

    #[Number]
    public ?int $words;

    #[Boolean]
    public bool $pinned;

    #[Internal, Textarea(localized: true)]
    public ?string $editorNote;

    #[Internal, Number]
    public int $budget;
}

#[PublicRead]
class Note extends Entry
{
    #[Textarea(localized: true)]
    public ?string $text;
}

/* No #[PublicRead]: only a token reads it. */
class Memo extends Entry
{
    #[Textarea(localized: true)]
    public ?string $body;

    #[Select(options: ['staff', 'board'])]
    public string $audience;

    #[Internal, Text]
    public ?string $secretCode;
}

/* The suite writes only to these two, so what it reads of the others stays the seed's. */
#[PublicRead]
class Sample extends Entry
{
    #[Text(required: true, max: 8)]
    public string $code;

    #[Text(localized: true)]
    public ?string $caption;

    #[Textarea(localized: true)]
    public ?string $notes;

    #[Text(localized: true)]
    public ?string $motto = 'hello';

    #[Number(min: 1, max: 10)]
    public int $quantity;

    #[Number]
    public ?int $rank;

    #[Number(min: -1.5, max: 99.5)]
    public ?float $score;

    #[Number]
    public float $weight = 1.5;

    #[Boolean]
    public bool $active;

    #[Boolean]
    public ?bool $checked;

    #[Date(localized: true)]
    public ?CarbonImmutable $day;

    #[Date(time: true)]
    public ?CarbonImmutable $at;

    #[Select(options: ['s', 'm', 'l'])]
    public string $size = 'm';

    #[Select(options: ['warm', 'cool'])]
    public ?string $tone = 'warm';

    #[Internal, Text]
    public ?string $secret;

    #[Internal, Number]
    public int $tier = 3;
}

class Scrap extends Entry
{
    #[Textarea(localized: true)]
    public ?string $text;
}

/* The globals the suite writes: `sample`'s fields, with a localized `heading` in the title's place. */
#[PublicRead]
class Banner extends GlobalSet
{
    #[Text(required: true, localized: true)]
    public string $heading;

    #[Text(required: true, max: 8)]
    public string $code;

    #[Text(localized: true)]
    public ?string $caption;

    #[Textarea(localized: true)]
    public ?string $notes;

    #[Text(localized: true)]
    public ?string $motto = 'hello';

    #[Number(min: 1, max: 10)]
    public int $quantity;

    #[Number]
    public ?int $rank;

    #[Number(min: -1.5, max: 99.5)]
    public ?float $score;

    #[Number]
    public float $weight = 1.5;

    #[Boolean]
    public bool $active;

    #[Boolean]
    public ?bool $checked;

    #[Date(localized: true)]
    public ?CarbonImmutable $day;

    #[Date(time: true)]
    public ?CarbonImmutable $at;

    #[Select(options: ['s', 'm', 'l'])]
    public string $size = 'm';

    #[Select(options: ['warm', 'cool'])]
    public ?string $tone = 'warm';

    #[Internal, Text]
    public ?string $secret;

    #[Internal, Number]
    public int $tier = 3;
}

class Vault extends GlobalSet
{
    #[Textarea(localized: true)]
    public ?string $text;

    #[Internal, Text]
    public ?string $secret;
}
