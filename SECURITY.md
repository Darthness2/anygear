# Security

AnyGear runs on people's computers and talks to their devices, so security problems matter. Please
report them privately, not as a public issue.

## Reporting a problem

Use GitHub's [private vulnerability report form](https://github.com/Darthness2/anygear/security/advisories/new)
(Security, then Report a vulnerability). Say what's affected (the desktop app, the background
service, the command-line tool or the website), the version, and how to reproduce it.

You'll get an answer as soon as the maintainer can, and credit in the release notes if you'd like
it. Please give a reasonable time for a fix before telling anyone else.

## What counts

For example:

- Another program or user on the same computer making the AnyGear service change a device, or read
  anything it shouldn't.
- AnyGear writing to a device without a matching definition, or a definition or imported profile
  making it send something it shouldn't.
- Serial numbers, typed input or other private data leaving the computer.
- An update that isn't checked against AnyGear's signing key, or the app opening something other
  than AnyGear's own pages.
- Problems on anygear.app, including the browser version at /app.

## Supported versions

Only the latest release gets security fixes. The app updates itself, and tells you when an update
is ready.
