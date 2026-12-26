// Streamer.bot > Execute C# Code. Set the private key in a local bridgeKey argument.
using System;
using System.Net;
using System.Text;
using System.Text.RegularExpressions;

public partial class CPHInline
{
    public bool Execute()
    {
        string key, action, id, user, title, artist;
        if (!CPH.TryGetArg("bridgeKey", out key) || String.IsNullOrWhiteSpace(key))
            return false;
        CPH.TryGetArg("bridgeArtist", out artist);
        CPH.TryGetArg("bridgeUser", out user);
        CPH.TryGetArg("bridgeTitle", out title);
        CPH.TryGetArg("bridgeId", out id);
        if (!CPH.TryGetArg("bridgeEvent", out action))
        {
            string sender, message;
            if (!CPH.TryGetArg("userName", out sender) || !CPH.TryGetArg("message", out message)
                || !CPH.TryGetArg("msgId", out id)) return true;
            // Only confirmed replies from the configured bot, never viewer commands.
            string bot, pattern;
            if (!CPH.TryGetArg("bridgeBot", out bot)) bot = "streamelements";
            if (!String.Equals(sender, bot, StringComparison.OrdinalIgnoreCase)) return true;
            if (!CPH.TryGetArg("bridgePattern", out pattern))
                pattern = @"^@?(?<user>\w+),\s+added\s+(?<title>.+?)\s+to the queue(?:\s|$)";
            Match match = Regex.Match(message, pattern,
                RegexOptions.IgnoreCase, TimeSpan.FromMilliseconds(100));
            if (!match.Success) return true;
            user = match.Groups["user"].Value;
            title = match.Groups["title"].Value;
            action = "enqueue";
        }
        var body = new System.Collections.Specialized.NameValueCollection();
        body["event"] = action;
        body["id"] = id;
        if (!String.IsNullOrEmpty(user)) body["user"] = user;
        if (!String.IsNullOrEmpty(title)) body["title"] = title;
        if (!String.IsNullOrEmpty(artist)) body["artist"] = artist;
        try
        {
            using (var client = new WebClient())
            {
                client.Proxy = null;
                client.Encoding = Encoding.UTF8;
                client.Headers["Authorization"] = "Bearer " + key;
                client.UploadValues("http://127.0.0.1:5000/requests", body);
            }
            return true;
        }
        catch (WebException e)
        {
            CPH.LogError("SMTC Bridge: " + e.Message);
            return false;
        }
    }
}

