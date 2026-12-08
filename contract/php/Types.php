<?php

/* The types of ../fixtures/seed.json. Every entry type's title is localized without saying so. */

namespace Contract;

use Carbon\CarbonImmutable;
use Mainstay\Content\Entry;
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
