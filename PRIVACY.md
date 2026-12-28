# Outatime privacy policy

Outatime is a Windows desktop app that shows alerts before your calendar events.

## What the app accesses

When you sign in with Google, Outatime asks for read-only access to the list of your calendars
(`calendar.calendarlist.readonly`), for read-only access to your events
(`calendar.events.readonly`) and for your email address (`openid`, `email`). It reads your calendar
list and your events, including titles, times, locations, descriptions, attendees and meeting
links. It never creates, changes or deletes anything in your calendars.

When you sign in with Microsoft (Outlook, personal or work/school account), Outatime asks for
read-only access to your calendars (`Calendars.Read`), for your basic profile, to know the
account's email address (`User.Read`), and to stay signed in (`offline_access`). It reads the same
kind of calendar and event data through Microsoft Graph, and never creates, changes or deletes
anything.

If you add a calendar by its web address (an ICS feed), Outatime downloads that file from the
address you gave it, and nothing else. The address of a private feed works like a password, so
it is stored in the Windows Credential Manager, not in the database or the logs.

## Where the data goes

All data stays on your computer.

- Calendar data is cached in a local database in `%APPDATA%\Outatime`.
- Sign-in tokens and the addresses of ICS feeds are stored in the Windows Credential Manager.
- Outatime has no server. Your data is not sent to the developer or to any third party, and
  the app contains no analytics or advertising.
- Your data is not used with any AI or machine-learning service, and not used to train models.
- The app talks to Google's APIs (`googleapis.com`, `accounts.google.com`), to Microsoft's
  (`login.microsoftonline.com`, `graph.microsoft.com`), only for accounts you add, to the servers of the
  ICS calendars you add, and, to look for
  updates, to the GitHub releases of this project (`api.github.com`, `github.com`). The update
  check sends no personal data and can be turned off in Settings, Info.
- A link to a donation page can open in your browser, only when you click it.

## Sharing, transfer and disclosure of Google user data

Outatime does not share, transfer, sell or disclose Google user data to anyone: not to the
developer, and not to any third party. Google user data (your email address, your calendar list
and your events) goes from Google directly to your computer and stays there.

- The other services the app contacts (Microsoft, the servers of the ICS calendars you add, and
  GitHub for updates) never receive Google user data from the app.
- When you choose to join a meeting or open an event, its link opens in your default browser. The
  site behind that link (for example Google Meet or Zoom) then receives the address you opened, as
  with any link.

## Security

- All communication with Google's and Microsoft's APIs and with the update server uses HTTPS (TLS), so data is
  encrypted in transit.
- Sign-in tokens and the addresses of ICS feeds are kept in the Windows Credential Manager,
  which protects them with your Windows account. They are never written to the database or the logs.
- The local database and its cache live in your user profile (`%APPDATA%\Outatime`), so they are
  accessible only to your Windows account and to administrators of the computer.

## How long data is kept

Outatime keeps calendar data on your computer only as long as the account is connected.
The cache is refreshed at each sync, and events that are no longer returned by the calendar service are dropped
from it, as are events that ended more than a day ago. When you remove an account, its token and cached data are deleted at once. Nothing is kept
anywhere else, because the developer receives no data.

## Google API Services User Data Policy

Outatime's use and transfer of information received from Google APIs adheres to the
[Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy),
including the Limited Use requirements.

## Your control

- Remove an account in the app (Settings, Calendars, Remove) to delete its sign-in token or feed address and its
  cached data from your computer.
- You can revoke Outatime's access at any time: for Google at https://myaccount.google.com/permissions,
  for personal Microsoft accounts at https://account.live.com/consent/Manage, for work or school
  accounts at https://myapplications.microsoft.com.
- Uninstalling the app and deleting `%APPDATA%\Outatime` removes everything it stored.

## Contact

Questions about this policy: open an issue in the project's GitHub repository.

_Last updated: 28 December 2026._
