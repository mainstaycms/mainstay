<?php

/* The types of ../fixtures/seed.json. Every entry type's title is localized without saying so; a global has none. */

namespace Contract;

use Carbon\CarbonImmutable;
use Mainstay\Content\Block;
use Mainstay\Content\Document;
use Mainstay\Content\Entry;
use Mainstay\Content\GlobalSet;
use Mainstay\Content\HoldsPage;
use Mainstay\Content\Media;
use Mainstay\Content\PublicRead;
use Mainstay\Content\Taxonomy;
use Mainstay\Fields\Blocks;
use Mainstay\Fields\Boolean;
use Mainstay\Fields\Date;
use Mainstay\Fields\File;
use Mainstay\Fields\Image;
use Mainstay\Fields\Internal;
use Mainstay\Fields\Number;
use Mainstay\Fields\Relation;
use Mainstay\Fields\RichText;
use Mainstay\Fields\Select;
use Mainstay\Fields\Terms;
use Mainstay\Fields\Text;
use Mainstay\Fields\Textarea;
use Mainstay\Site\Route;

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

/* Relations, slice 8: `story` points at a public and a private type and at itself, and is only read. */
#[PublicRead]
class Person extends Entry
{
    #[Textarea(localized: true)]
    public ?string $bio;

    #[Internal, Number]
    public int $rate;

    #[Relation(to: Person::class)]
    public ?Person $mentor;
}

class Dossier extends Entry
{
    #[Text(required: true)]
    public string $code;

    #[Internal, Text]
    public ?string $secret;
}

#[PublicRead]
class Story extends Entry
{
    #[Relation(to: Person::class)]
    public ?Person $author;

    #[Relation(to: Person::class)]
    public array $editors;

    #[Relation(to: Dossier::class)]
    public ?Dossier $file;

    #[Relation(to: [Person::class, Story::class])]
    public array $refs;
}

/* The suite writes relations here, to entries it creates in `sample` and `scrap`. */
#[PublicRead]
class Link extends Entry
{
    #[Relation(required: true, to: Sample::class)]
    public ?Sample $lead;

    #[Relation(to: [Sample::class, Scrap::class])]
    public Sample|Scrap|null $either;

    #[Relation(to: Sample::class)]
    public array $many;

    #[Relation(to: [Sample::class, Scrap::class])]
    public array $mixed;
}

#[PublicRead]
class Board extends GlobalSet
{
    #[Relation(localized: true, to: Sample::class)]
    public ?Sample $lead;

    #[Relation(required: true, to: [Sample::class, Scrap::class])]
    public array $picks;
}

/* Terms the suite only reads: a public taxonomy with a localized field and an internal one, and a private one. */
#[PublicRead]
class Tag extends Taxonomy
{
    #[Text(localized: true)]
    public ?string $slug;

    #[Internal, Text]
    public ?string $note;
}

class Topic extends Taxonomy {}

/* The taxonomy the suite creates and trashes terms in. */
#[PublicRead]
class Label extends Taxonomy {}

#[PublicRead]
class Guide extends Entry
{
    #[Terms(of: Tag::class)]
    public array $tags;

    #[Terms(of: Topic::class)]
    public array $topics;
}

/* The suite writes terms here, to tags of the seed and to labels it creates. */
#[PublicRead]
class Card extends Entry
{
    #[Terms(of: Tag::class)]
    public array $tags;

    #[Terms(required: true, of: Label::class)]
    public array $labels;
}

/* The suite writes documents here: the implicit content, and a required rich text field shared by every locale. */
#[PublicRead]
class Essay extends Entry
{
    #[RichText(required: true)]
    public Document $lede;
}

/* A global holds no content; this one holds a localized rich text field. The suite writes it, so the seed leaves it unwritten. */
#[PublicRead]
class Notice extends GlobalSet
{
    #[RichText(localized: true)]
    public ?Document $body;
}

/* Drafts, slice 11: the global the suite drafts and publishes, so `banner`'s first tests still find it unwritten. */
#[PublicRead]
class Ticker extends GlobalSet
{
    #[Text(required: true, localized: true)]
    public string $headline;

    #[Text]
    public ?string $code;

    #[Internal, Text]
    public ?string $secret;
}

/* Paths, slice 12: the suite writes pages. A path is built from a shared and a localized field, and its
   Dutch pattern has a segment of its own. */
#[PublicRead]
#[Route(['en' => '/{section}/{slug}', 'nl' => '/{section}/pagina/{slug}'])]
class Page extends Entry
{
    #[Text(required: true)]
    public string $section;

    #[Text(required: true, localized: true)]
    public string $slug;

    #[Relation(to: Page::class)]
    public ?Page $parent;
}

/* A private type whose one path names no field, and which a page can collide with. */
#[Route('/news/about')]
class Brief extends Entry {}

/* Media, slice 13: the type the suite reads images and files through, its entries seeded. Two images
   are cropped to a size and scaled to another, one larger than any original; one field is localized
   and one internal. */
#[PublicRead]
class Album extends Entry
{
    #[Image(sizes: ['square' => [120, 120], 'wide' => [300], 'huge' => [1200, 400]])]
    public ?Media $cover;

    #[Image(localized: true, sizes: ['thumb' => [160, 90]])]
    public ?Media $backdrop;

    #[File]
    public ?Media $leaflet;

    #[Internal, Image(sizes: ['thumb' => [160, 90]])]
    public ?Media $proof;
}

/* The suite writes images and files here: a required image, a localized one, a file field taking
   PDFs only and one taking every document, and an album, embedded with its own. */
#[PublicRead]
class Gallery extends Entry
{
    #[Image(required: true, sizes: ['thumb' => [160, 90]])]
    public ?Media $photo;

    #[Image(localized: true, sizes: ['thumb' => [160, 90]])]
    public ?Media $snap;

    #[File(accept: ['pdf'])]
    public ?Media $paper;

    #[File]
    public ?Media $attachment;

    #[Relation(to: Album::class)]
    public ?Album $album;
}

/* A global holding an image and a file. The suite writes it, so the seed leaves it unwritten. */
#[PublicRead]
class Emblem extends GlobalSet
{
    #[Image(sizes: ['thumb' => [160, 90]])]
    public ?Media $logo;

    #[File]
    public ?Media $sheet;
}

/* Blocks, slice 14: the site blocks the two types below name. A hero and a figure hold nothing inside them, a
   grid only tiles, a column tiles, figures, callouts, columns and text. Every field type a block may hold is
   here once: a block holds no terms, nor a localized or internal field. */
class Hero extends Block
{
    #[Text(required: true, max: 40)]
    public string $headline;

    #[Textarea]
    public ?string $intro;

    #[Select(options: ['light', 'dark'])]
    public string $tone = 'light';

    #[Boolean]
    public bool $wide = false;
}

class Tile extends Block
{
    #[Text(required: true)]
    public string $title;

    #[Number(min: 1, max: 4)]
    public int $span = 1;

    #[Number(min: 0, max: 10)]
    public ?float $weight;

    #[Date]
    public ?CarbonImmutable $day;

    #[Date(time: true)]
    public ?CarbonImmutable $at;

    #[Relation(to: Person::class)]
    public ?Person $person;

    #[Relation(to: [Person::class, Dossier::class])]
    public array $refs;

    #[Relation(to: Sample::class)]
    public ?Sample $sample;
}

/* Its image declares a size no other field does, which every image is copied at too. */
class Figure extends Block
{
    #[Image(required: true, sizes: ['strip' => [200, 50]])]
    public ?Media $photo;

    #[Text]
    public ?string $caption;

    #[File(accept: ['pdf'])]
    public ?Media $attachment;
}

class Callout extends Block
{
    #[RichText]
    public ?Document $body;
}

#[Blocks([Tile::class])]
class Grid extends Block
{
    #[Number(min: 1, max: 6)]
    public int $columns = 3;
}

#[Blocks([Tile::class, Figure::class, Callout::class, Column::class], text: true)]
class Column extends Block {}

/* The suite writes landings: a routed type, as PHP names blocks only for a type with a page. */
#[PublicRead]
#[Route('/landing/{slug}')]
#[Blocks([Hero::class, Grid::class, Column::class, Figure::class, Callout::class])]
class Landing extends Entry
{
    #[Text(required: true, localized: true)]
    public string $slug;
}

/* Seeded with blocks, among them some written around the API. No route, so PHP's seed loader builds no path:
   PHP names blocks for it as a type edited as a page. */
#[PublicRead]
#[Blocks([Hero::class, Grid::class, Column::class, Figure::class, Callout::class])]
class Showcase extends Entry implements HoldsPage
{
    public static function heading(): string
    {
        return 'Showcases';
    }
}

/* MCP, slice 16: the global the suite writes over MCP, so every other global's first tests still find it unwritten. */
#[PublicRead]
class Slogan extends GlobalSet
{
    #[Text(required: true, localized: true)]
    public string $line;
}
