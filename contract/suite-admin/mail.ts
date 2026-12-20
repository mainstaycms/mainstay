import { createServer, type Server, type Socket } from 'node:net'

/*
 | The suite's own mail sink: an SMTP server on 127.0.0.1 at MAINSTAY_SMTP_PORT, which the app under test is
 | configured to send its mail to. Plain SMTP, no TLS and no AUTH offered, every message taken and kept here.
 */
export const smtpPort = Number(process.env.MAINSTAY_SMTP_PORT)

if (!Number.isInteger(smtpPort) || smtpPort <= 0) throw new Error('Set MAINSTAY_SMTP_PORT to the port the app under test sends its mail to on 127.0.0.1')

export interface Mail {
  /* The envelope's recipients, lowercased. */
  to: string[]
  subject: string
  /* The text/plain part, decoded. */
  text: string
}

/* How long a mail may take to arrive after the answer that sent it ("Mail" in contract/identity.md). */
export const MAIL_WITHIN_MS = 5_000

const unfoldedHeaders = (head: string): Map<string, string> => {
  const headers = new Map<string, string>()
  for (const line of head.replace(/\r\n[ \t]+/g, ' ').split('\r\n')) {
    const colon = line.indexOf(':')
    if (colon > 0) headers.set(line.slice(0, colon).trim().toLowerCase(), line.slice(colon + 1).trim())
  }
  return headers
}

const decodedWords = (value: string): string =>
  value.replace(/=\?([^?]+)\?([QqBb])\?([^?]*)\?=/g, (_word, _charset: string, encoding: string, text: string) =>
    encoding.toUpperCase() === 'B'
      ? Buffer.from(text, 'base64').toString('utf8')
      : Buffer.from(text.replace(/_/g, ' ').replace(/=([0-9A-Fa-f]{2})/g, (_hex, hex: string) => String.fromCharCode(parseInt(hex, 16))), 'latin1').toString('utf8'))

const decodedBody = (body: string, encoding: string): string => {
  if (encoding === 'base64') return Buffer.from(body.replace(/\s+/g, ''), 'base64').toString('utf8')
  if (encoding === 'quoted-printable') {
    const bytes = body.replace(/=\r\n/g, '').replace(/=([0-9A-Fa-f]{2})/g, (_hex, hex: string) => String.fromCharCode(parseInt(hex, 16)))
    return Buffer.from(bytes, 'latin1').toString('utf8')
  }
  return Buffer.from(body, 'latin1').toString('utf8')
}

/* The first text/plain part of a MIME entity, at any depth of multipart. */
const plainTextOf = (entity: string): string | null => {
  const split = entity.indexOf('\r\n\r\n')
  const headers = unfoldedHeaders(split === -1 ? entity : entity.slice(0, split))
  const body = split === -1 ? '' : entity.slice(split + 4)
  const contentType = headers.get('content-type') ?? 'text/plain'

  if (/^multipart\//i.test(contentType)) {
    const boundary = contentType.match(/boundary="?([^";]+)"?/i)?.[1]
    if (!boundary) return null
    for (const part of body.split(`--${boundary}`).slice(1)) {
      if (part.startsWith('--')) break
      const text = plainTextOf(part.replace(/^\r\n/, ''))
      if (text !== null) return text
    }
    return null
  }

  return /^text\/plain\b/i.test(contentType) ? decodedBody(body, (headers.get('content-transfer-encoding') ?? '7bit').toLowerCase()) : null
}

export class MailSink {
  readonly mails: Mail[] = []
  private server: Server | null = null

  async start(): Promise<void> {
    this.server = createServer((socket) => this.converse(socket))
    await new Promise<void>((resolve, reject) => {
      this.server!.once('error', reject)
      this.server!.listen(smtpPort, '127.0.0.1', resolve)
    })
  }

  async stop(): Promise<void> {
    await new Promise<void>((resolve) => (this.server ? this.server.close(() => resolve()) : resolve()))
  }

  /* The mails to this address so far. */
  to(email: string): Mail[] {
    return this.mails.filter((mail) => mail.to.includes(email.toLowerCase()))
  }

  /* The next mail to this address beyond the `seen` it already had, waiting for it up to MAIL_WITHIN_MS. */
  async next(email: string, seen = this.to(email).length): Promise<Mail> {
    const deadline = Date.now() + MAIL_WITHIN_MS
    while (Date.now() < deadline) {
      const mails = this.to(email)
      if (mails.length > seen) return mails[seen]!
      await new Promise((resolve) => setTimeout(resolve, 50))
    }
    throw new Error(`No mail to ${email} within ${MAIL_WITHIN_MS} ms`)
  }

  /* That nothing more reaches these addresses: waits out the time a mail may take. */
  async expectNoneBeyond(counts: Map<string, number>): Promise<void> {
    await new Promise((resolve) => setTimeout(resolve, MAIL_WITHIN_MS))
    for (const [email, seen] of counts) {
      if (this.to(email).length !== seen) throw new Error(`A mail reached ${email}: ${JSON.stringify(this.to(email).slice(seen))}`)
    }
  }

  private converse(socket: Socket): void {
    let buffered = ''
    let data: string[] | null = null
    let recipients: string[] = []
    const reply = (line: string) => socket.write(`${line}\r\n`)

    reply('220 mainstay-suite ESMTP')
    socket.on('error', () => socket.destroy())
    socket.on('data', (chunk: Buffer) => {
      buffered += chunk.toString('latin1')
      let end: number
      while ((end = buffered.indexOf('\r\n')) !== -1) {
        const line = buffered.slice(0, end)
        buffered = buffered.slice(end + 2)

        if (data !== null) {
          if (line === '.') {
            this.keep(data.join('\r\n'), recipients)
            data = null
            recipients = []
            reply('250 kept')
          } else {
            data.push(line.startsWith('.') ? line.slice(1) : line)
          }
          continue
        }

        const verb = line.slice(0, 4).toUpperCase()
        if (verb === 'EHLO' || verb === 'HELO') reply('250 mainstay-suite')
        else if (verb === 'MAIL') reply('250 ok')
        else if (verb === 'RCPT') {
          recipients.push((line.match(/<([^>]*)>/)?.[1] ?? '').toLowerCase())
          reply('250 ok')
        } else if (verb === 'DATA') {
          data = []
          reply('354 end with .')
        } else if (verb === 'RSET') {
          recipients = []
          reply('250 ok')
        } else if (verb === 'NOOP') reply('250 ok')
        else if (verb === 'QUIT') {
          reply('221 bye')
          socket.end()
        } else reply('502 not here')
      }
    })
  }

  private keep(message: string, recipients: string[]): void {
    const split = message.indexOf('\r\n\r\n')
    const headers = unfoldedHeaders(split === -1 ? message : message.slice(0, split))
    this.mails.push({ to: recipients, subject: decodedWords(headers.get('subject') ?? ''), text: plainTextOf(message) ?? '' })
  }
}

/* Every web address in a mail's text. */
export const linksIn = (mail: Mail): string[] => [...mail.text.matchAll(/https?:\/\/[^\s<>"')\]]+/g)].map((match) => match[0])

/* The first address in a mail's text that begins with `prefix`. */
export const linkIn = (mail: Mail, prefix: string): URL => {
  const link = linksIn(mail).find((candidate) => candidate.startsWith(prefix))
  if (!link) throw new Error(`No address beginning ${prefix} in the mail:\n${mail.text}`)
  return new URL(link)
}
