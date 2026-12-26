# Connecting your accounts

## Gmail

Google doesn't let other apps use your normal password. Instead it gives you a separate **app password** for each app. You do this once per Gmail account and it takes about a minute.

1. In Maily, open **Settings**, choose **Add Gmail**, type your address and press **Continue with Google**.
2. Google opens on that account. Sign in as usual if it asks.
3. Type **Maily** as the name, press **Create**, and copy the 16 letters.
4. Go back to Maily. It picks up the letters and connects by itself, then is ready for the next account.

Maily looks at the clipboard only while it is waiting in this form, uses only text shaped like an app password, and clears it afterwards.

If Google says app passwords aren't available, turn on [2-Step Verification](https://myaccount.google.com/signinoptions/twosv) first. Some work and school accounts don't allow app passwords at all.

An app password gives full access to your mail, so don't share it. Maily stores it encrypted, so only you can use it on this computer. To take access away, delete it at <https://myaccount.google.com/apppasswords>. Changing your Google password also removes it.

## Google Meet

You don't need to set anything up. The first call asks you to sign in to Google in the call window, and it is remembered. **Schedule** opens Google Calendar with the meeting filled in: press **Add Google Meet video conferencing**, then **Save**.

On macOS and Linux this happens in a browser window. On Windows, if Google refuses to sign you in inside Maily, calls open in a Microsoft Edge window from then on. You can switch under **Settings, Calls open in**.

## Outlook, Hotmail, Live and Microsoft 365

Microsoft no longer lets apps sign in with any kind of password, so Outlook needs an app ID that you create once. After that, adding an account is just Microsoft's normal sign-in page.

1. Open <https://entra.microsoft.com> and sign in.
   - Microsoft now requires a directory to register an app. If you don't have one, it offers to create one. It may ask for a payment card, so read the page before you agree to anything.
2. Open **App registrations**, then **New registration**.
3. Under **Supported account types**, choose the option that includes **any organizational directory and personal Microsoft accounts**.
4. Under **Redirect URI**, choose **Public client/native (mobile & desktop)** and enter `http://localhost`.
5. Press **Register** and copy the **Application (client) ID**. There is no secret.
6. In Maily, choose **Add Outlook** and paste the ID. Your browser opens to sign in.

A work or school account may say that an administrator has to approve the app. Only that organization can do so.

## Optional: Gmail with a Google app ID

You only need this if you want Maily to list your Google Calendar meetings and create them without opening Google Calendar. Start from **Settings, Advanced, Add Gmail with a Google app ID**. The app ID and secret are stored encrypted. Don't share the secret.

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
8. In Maily, paste both. Your browser opens.
9. Google shows a warning that it hasn't verified this app. That is expected, because the app is yours. Choose **Advanced**, then **Go to Maily**.
10. Tick **every** box on the permission page, then continue.

Repeat steps 8 to 10 for each Gmail account. After the first one, Maily no longer asks for the IDs.

### What Maily may do with Gmail

| Permission | Used for |
|---|---|
| Read, write and send mail | Showing, sending, starring, archiving and trashing. It can't delete mail permanently. |
| Calendar events | Listing and creating meetings |
| Meet links it created | Starting a call right away |

## Taking access away

Remove the account in Maily's settings, then also remove Maily here:

- Gmail app passwords: <https://myaccount.google.com/apppasswords>
- Google app ID: <https://myaccount.google.com/connections>
- Microsoft: <https://account.live.com/consent/Manage>
