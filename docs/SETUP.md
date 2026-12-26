# Connecting your accounts

You do this once. Maily uses app IDs that belong to you, so no other company sits between you and your mail.

Paste the IDs into **Maily, Settings, Accounts**. They are stored encrypted for your Windows user. Don't share the client secret or put it in chat, email or a repository.

Google and Microsoft rename menus from time to time. If a label below doesn't match, look for the closest one.

## Google (Gmail, Calendar and Meet)

1. Open <https://console.cloud.google.com> and create a project. Any name works, for example "Maily".
2. Open **APIs & Services, Library** and enable these three:
   - Gmail API
   - Google Calendar API
   - Google Meet REST API
3. Open **Google Auth Platform** and fill in the app name and your email address.
4. Under **Audience**, choose **External**.
   - Don't choose *Personal mode*. It works only for the one account that created the project, and that choice can't be changed later.
5. Still under **Audience**, press **Publish app** so that the status is **In production**.
   - If it stays in *Testing*, Google signs you out every 7 days.
   - You don't need to send the app for verification for your own use. Google allows up to 100 people without it.
6. Open **Clients**, choose **Create client**, and pick **Desktop app** as the type.
7. Copy the **Client ID** and the **Client secret**.
8. In Maily, choose **Add Gmail** and paste both. Your browser opens.
9. Google shows a warning that it hasn't verified this app. That is expected, because the app is yours. Choose **Advanced**, then **Go to Maily**.
10. Tick **every** box on the permission page, then continue.

Repeat steps 8 to 10 for each Gmail account. After the first one, Maily no longer asks for the IDs.

### What Maily may do with Gmail

| Permission | Used for |
|---|---|
| Read, write and send mail | Showing, sending, starring, archiving and trashing. It can't delete mail permanently. |
| Calendar events | Listing and creating meetings |
| Meet links it created | Starting a call right away |

## Microsoft (Outlook, Hotmail, Live and Microsoft 365)

1. Open <https://entra.microsoft.com> and sign in.
   - Microsoft now requires a directory to register an app. If you don't have one, it offers to create one. It may ask for a payment card, so read the page before you agree to anything.
2. Open **App registrations**, then **New registration**.
3. Under **Supported account types**, choose the option that includes **any organizational directory and personal Microsoft accounts**.
4. Under **Redirect URI**, choose **Public client/native (mobile & desktop)** and enter `http://localhost`.
5. Press **Register** and copy the **Application (client) ID**. There is no secret.
6. In Maily, choose **Add Outlook** and paste the ID. Your browser opens to sign in.

A work or school account may say that an administrator has to approve the app. Only that organization can do so.

## Google Meet calls

The first call asks you to sign in to Google inside the call window. This is separate from adding a Gmail account, and is remembered.

If Google refuses to sign you in there, Maily opens calls in a Microsoft Edge window from then on. You can switch under **Settings, Calls open in**.

## Taking access away

Remove the account in Maily's settings, then also remove Maily here:

- Google: <https://myaccount.google.com/connections>
- Microsoft: <https://account.live.com/consent/Manage>
