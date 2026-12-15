package com.openwaterplotter.chartplotter

import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.os.ParcelFileDescriptor
import org.json.JSONArray
import org.json.JSONObject
import uniffi.chartcore_uniffi.BoatNetwork
import java.net.Inet4Address

// Boat data goes over the boat's network, never over mobile data (FR-DAT-013).
// A phone can be on the boat's Wi-Fi and on mobile data at once, and where the Wi-Fi has no
// internet, as on many boats, Android uses mobile data for everything that doesn't ask. So each
// boat connection asks, through this. Charts and forecasts don't: they use what Android picks.

/**
 * Puts the core's boat connections on `network`; with none, nothing is opened. (Called from the
 * core's threads, and may not throw.)
 */
internal object BoatLan : BoatNetwork {
    @Volatile var network: Network? = null

    override fun bindSocket(fd: Int): Boolean {
        val n = network ?: return false
        // (`fromFd` makes a copy of the number for the same socket, and closing it leaves the core's.)
        return runCatching { ParcelFileDescriptor.fromFd(fd).use { n.bindSocket(it.fileDescriptor) } }.isSuccess
    }

    override fun resolve(host: String): List<String> {
        val n = network ?: return emptyList()
        return runCatching { n.getAllByName(host).mapNotNull { it.hostAddress } }.getOrDefault(emptyList())
    }
}

/** A Wi-Fi name as Android gives it: quoted when it's a name, "<unknown ssid>" when it won't say. */
internal fun unquoted(raw: String?): String =
    if (raw != null && raw.length >= 2 && raw.startsWith("\"") && raw.endsWith("\"")) raw.substring(1, raw.length - 1) else ""

/**
 * The Wi-Fi and cable networks this device is on (CoreService's network callback keeps it),
 * whether or not Android uses one of them for the internet.
 */
internal class Lans {
    private class Lan(var caps: NetworkCapabilities? = null, var links: LinkProperties? = null)

    private val all = LinkedHashMap<Network, Lan>()

    fun caps(n: Network, caps: NetworkCapabilities) { all.getOrPut(n) { Lan() }.caps = caps }
    fun links(n: Network, links: LinkProperties) { all.getOrPut(n) { Lan() }.links = links }
    fun lost(n: Network) { all.remove(n) }
    fun clear() = all.clear()

    private fun has(lan: Lan, transport: Int) = lan.caps?.hasTransport(transport) == true

    /** Never mobile data, nor a VPN (which can go over it). */
    private fun usable() = all.filterValues {
        (has(it, NetworkCapabilities.TRANSPORT_WIFI) || has(it, NetworkCapabilities.TRANSPORT_ETHERNET)) &&
            !has(it, NetworkCapabilities.TRANSPORT_CELLULAR) && !has(it, NetworkCapabilities.TRANSPORT_VPN)
    }

    /** How many Wi-Fi networks this device is on. */
    fun wifiCount() = usable().count { has(it.value, NetworkCapabilities.TRANSPORT_WIFI) }

    /**
     * The Wi-Fi's name as the network callback gave it (Android 12 on, asked with
     * FLAG_INCLUDE_LOCATION_INFO): "" when it didn't say (no location permission, or older
     * Android), and the caller asks WifiManager instead.
     */
    fun wifiName(n: Network?): String {
        if (android.os.Build.VERSION.SDK_INT < 31) return ""
        val info = n?.let { all[it]?.caps?.transportInfo } as? android.net.wifi.WifiInfo ?: return ""
        return unquoted(info.ssid)
    }

    /** The one for boat data: Wi-Fi (the core checks it's the boat's), else a cable. */
    fun forBoat(): Network? = usable().entries.let { e ->
        (e.firstOrNull { has(it.value, NetworkCapabilities.TRANSPORT_WIFI) } ?: e.firstOrNull())?.key
    }

    /** This device's addresses on it, for the core (boat_net::Own). */
    fun own(n: Network?): JSONArray {
        val out = JSONArray()
        val links = n?.let { all[it]?.links } ?: return out
        val name = links.interfaceName ?: return out
        for (a in links.linkAddresses) {
            val ip = a.address as? Inet4Address ?: continue
            out.put(JSONObject().put("name", name).put("ip", ip.hostAddress).put("prefix", a.prefixLength))
        }
        return out
    }
}
