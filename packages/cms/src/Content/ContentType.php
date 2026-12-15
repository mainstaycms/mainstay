<?php

namespace Mainstay\Content;

use Carbon\CarbonImmutable;
use Illuminate\Support\Str;

abstract class ContentType
{
    /*
     | What the query layer fills beside the fields: the row, the locale it was
     | read in, who owns it, and when it was written, in UTC. Not fields -- no
     | attribute, so no form draws them and no declaration can claim their
     | names, which the schema reserves. Nobody owns what was written before
     | there were users, or by code on its own authority.
     */
    public int $id;

    public ?int $ownerId;

    /* Who put the live version there: the user whose publish or write
       changed it, none for code on its own authority or for what was
       written before anyone was named. */
    public ?int $publishedBy;

    public string $locale;

    public ?CarbonImmutable $createdAt;

    public ?CarbonImmutable $updatedAt;

    /*
     | The rich text fields the read found holding no document where their
     | property cannot hold the null that reads as: left unset, as a field the
     | reader may not see is, so a template fails where it reads one, but
     | null to the API, which must tell the two apart. Private, as Entry's
     | template is, so no declaration loses the name to it.
     |
     | @var list<string>
     */
    // Read and written by reflection, which the analyser cannot follow.
    // @phpstan-ignore property.onlyWritten
    private array $withoutDocument = [];

    /*
     | The name this type is known by everywhere it is not a class: its table,
     | its capability strings, its segment of an admin URL. Derived once here
     | rather than in each of them, because four derivations of the same name
     | are four chances for `blog_post` and `blogpost` to both exist.
     */
    public static function handle(): string
    {
        return Str::snake(class_basename(static::class));
    }
}
