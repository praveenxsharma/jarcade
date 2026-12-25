/*
	This file is part of FreeJ2ME.

	FreeJ2ME is free software: you can redistribute it and/or modify
	it under the terms of the GNU General Public License as published by
	the Free Software Foundation, either version 3 of the License, or
	(at your option) any later version.

	FreeJ2ME is distributed in the hope that it will be useful,
	but WITHOUT ANY WARRANTY; without even the implied warranty of
	MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
	GNU General Public License for more details.

	You should have received a copy of the GNU General Public License
	along with FreeJ2ME.  If not, see http://www.gnu.org/licenses/
*/
package javax.microedition.rms;

import java.io.File;
import java.io.FileOutputStream;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.nio.file.Path;
import java.util.Vector;
import java.util.Arrays;

import org.recompile.mobile.Mobile;
import org.recompile.mobile.SaveFiles;

public class RecordStore
{

	public static final int AUTHMODE_ANY = 1;
	public static final int AUTHMODE_PRIVATE = 0;


	private String name;

	private String appname;

	private static final java.util.Map<Path, RecordStore> opened = new java.util.HashMap<Path, RecordStore>();
	private volatile int openCount = 1;

	private String rmsFile;

	private File file;

	private int version = 0;

	private int nextid = 0;

	private Vector<byte[]> records;

	private Vector<RecordListener> listeners;

	private int lastModified = 0;

	private RecordStore(String recordStoreName, boolean createIfNecessary) throws RecordStoreException, RecordStoreNotFoundException
	{
		//System.out.println("> RecordStore "+recordStoreName);

		records = new Vector<byte[]>();
		listeners = new Vector<RecordListener>();

		records.add(new byte[]{}); // dummy record (record ids start at 1)

		int count;
		int offset;
		int reclen;

		name = recordStoreName;

		appname = Mobile.getPlatform().loader.suitename;

        try {
            file = SaveFiles.recordPath(appname, recordStoreName).toFile();
            rmsFile = file.getPath();
        } catch (Exception e) {
            throw new RecordStoreException("Invalid RMS path: " + e.getMessage());
        }

		if(!file.exists())
		{
			if(!createIfNecessary)
			{
				throw (new RecordStoreNotFoundException("Record Store Doesn't Exist: " + rmsFile));
			}

			try // Check Record Store File
			{
				//System.out.println("> Creating New Record Store "+appname+"/"+recordStoreName);
				version = 1;
				nextid = 1;
				count = 0;
				save();
				nextid = 1;
			}
			catch (Exception e)
			{
				//System.out.println("> Problem Opening Record Store (createIfNecessary "+createIfNecessary+"): "+rmsFile);
				System.out.println(e.getMessage());
				throw(new RecordStoreException("Problem Opening Record Store (createIfNecessary "+createIfNecessary+"): "+rmsFile));
			}
		}

		try // Read Records
		{
			Path path = Paths.get(file.getAbsolutePath());
			byte[] data = Files.readAllBytes(path);

            if (data.length < 6) throw new java.io.IOException("Incomplete RMS header");
            {
				offset = 0;
				version = getUInt16(data, offset); offset+=2;
				nextid = getUInt16(data, offset); offset+=2;
				count = getUInt16(data, offset); offset+=2;
				for(int i=0; i<count; i++)
				{
                    if (offset + 2 > data.length) throw new java.io.IOException("Incomplete RMS record length");
                    reclen = getUInt16(data, offset);
                    offset += 2;
                    if (reclen > data.length - offset) throw new java.io.IOException("Incomplete RMS record");
                    loadRecord(data, offset, reclen);
                    offset += reclen;
                }
                if (offset != data.length) throw new java.io.IOException("Unexpected RMS trailing data");
            }
		}
		catch (Exception e)
		{
			System.out.println("Problem Reading Record Store: "+rmsFile);
			System.out.println(e.getMessage());
			throw(new RecordStoreException("Problem Reading Record Store: "+rmsFile));
		}
	}

    private synchronized void save() throws RecordStoreException {
        // The historical format uses unsigned 16-bit fields; keep the same
        // bytes and reject overflowing record counts/lengths before replacement.
        if (nextid > 65535 || records.size() - 1 > 65535) {
            throw new RecordStoreException("Legacy RMS record limit reached");
        }
        for (int i = 1; i < records.size(); i++) {
            if (records.get(i).length > 65535) throw new RecordStoreException("Legacy RMS record is too large");
        }
        try {
            SaveFiles.atomicWrite(file.toPath(), output -> {
                byte[] temp = new byte[2];
                setUInt16(temp, 0, version); output.write(temp);
                setUInt16(temp, 0, nextid); output.write(temp);
                setUInt16(temp, 0, records.size() - 1); output.write(temp);
                for (int i = 1; i < records.size(); i++) {
                    setUInt16(temp, 0, records.get(i).length); output.write(temp);
                    output.write(records.get(i));
                }
            });
        } catch (java.io.IOException e) {
            throw new RecordStoreException("Could not write RMS; previous record preserved: " + e.getMessage());
        }
    }

	private void loadRecord(byte[] data, int offset, int numBytes)
	{
		byte[] rec = Arrays.copyOfRange(data, offset, offset+numBytes);
		if(rec==null) { rec = new byte[]{}; }
		records.addElement(rec);
	}

	private int getUInt16(byte[] data, int offset)
	{
		int out = 0;

		out |= (((int)data[offset])   & 0xFF) << 8;
		out |= (((int)data[offset+1]) & 0xFF);

		return out | 0x00000000;
	}
	private void setUInt16(byte[] data, int offset, int val)
	{
		data[offset]   = (byte)((val>>8) & 0xFF);
		data[offset+1] = (byte)((val) & 0xFF);
	}

    private void ensureOpen() throws RecordStoreException {
        if (openCount <= 0) throw new RecordStoreException("Record store is closed");
    }

    public synchronized int addRecord(byte[] data, int offset, int numBytes) throws RecordStoreException {
        ensureOpen();
        byte[] record = Arrays.copyOfRange(data, offset, offset + numBytes);
        int previousId = nextid, previousVersion = version, previousModified = lastModified;
        records.addElement(record);
        lastModified = nextid++;
        version++;
        try { save(); }
        catch (RecordStoreException e) {
            records.remove(records.size() - 1);
            nextid = previousId; version = previousVersion; lastModified = previousModified;
            throw e;
        }
        for (int i = 0; i < listeners.size(); i++) listeners.get(i).recordAdded(this, lastModified);
        return lastModified;
    }

	public void addRecordListener(RecordListener listener)
	{
		listeners.add(listener);
	}

    public synchronized void closeRecordStore() {
        synchronized (RecordStore.class) {
            if (openCount > 0 && --openCount == 0) opened.remove(file.toPath());
        }
    }

    public synchronized void deleteRecord(int recordId) throws RecordStoreException, InvalidRecordIDException {
        ensureOpen();
        if (recordId < 1 || recordId >= records.size()) throw new InvalidRecordIDException("Invalid record ID");
        byte[] previous = records.get(recordId);
        int previousVersion = version;
        version++;
        records.set(recordId, new byte[]{});
        try { save(); }
        catch (RecordStoreException e) { records.set(recordId, previous); version = previousVersion; throw e; }
        for (int i = 0; i < listeners.size(); i++) listeners.get(i).recordDeleted(this, recordId);
    }

    public static synchronized void deleteRecordStore(String recordStoreName)
            throws RecordStoreException, RecordStoreNotFoundException {
        try {
            Path target = SaveFiles.recordPath(Mobile.getPlatform().loader.suitename, recordStoreName);
            if (opened.containsKey(target)) throw new RecordStoreException("Record store is open");
            if (!Files.deleteIfExists(target)) throw new RecordStoreNotFoundException("Record store not found");
        } catch (java.io.IOException e) { throw new RecordStoreException(e.getMessage()); }
    }

	public RecordEnumeration enumerateRecords(RecordFilter filter, RecordComparator comparator, boolean keepUpdated)
	{
		System.out.println("RecordStore.enumerateRecords");
		return new enumeration(filter, comparator, keepUpdated);
	}

	public long getLastModified() { return lastModified; }

	public String getName()
	{
		return name;
	}

	public int getNextRecordID()
	{
		//System.out.println("> getNextRecordID");
		return nextid;
	}

	public int getNumRecords()
	{
		//System.out.println("> getNumRecords");
		int count = 0;
		for(int i=1; i<records.size(); i++) // count deleted records
		{
			if(records.get(i).length==0) { count++; }
		}
		count = records.size()-(1+count);
		if(count<0) { count = 0; }
		return count;
	}

	public byte[] getRecord(int recordId) throws InvalidRecordIDException, RecordStoreException
	{
		//System.out.println("> getRecord("+recordId+")");
		if(recordId >= records.size())
		{
			//System.out.println("getRecord Invalid RecordId "+recordId);
			throw(new InvalidRecordIDException("(A) Invalid Record ID: "+recordId));
		}
		try
		{
			byte[] t = records.get(recordId);
			if(t.length==0) { return null; }
			return t;
		}
		catch (Exception e)
		{
			System.out.println("(getRecord) Record Store Exception: "+recordId);
			e.printStackTrace();
			throw(new RecordStoreException());
		}
	}

	public int getRecord(int recordId, byte[] buffer, int offset) throws InvalidRecordIDException, RecordStoreException
	{
		//System.out.println("> getRecord(id, buffer, offset)");
		byte[] temp = getRecord(recordId);

		if(temp == null)
		{
			return 0;
		}

		int len = temp.length;

		while (offset+len > buffer.length) { len--; }

		for(int i=0; i<len; i++)
		{
			buffer[offset+i] = temp[i];
		}
		return len;
	}

	public int getRecordSize(int recordId) throws InvalidRecordIDException, RecordStoreException
	{
		//System.out.println("> Get Record Size");
		return getRecord(recordId).length;
	}

	public int getSize() { return 32767; }

	public int getSizeAvailable() { return 65536; }

	public int getVersion() { return version; }

    public static String[] listRecordStores() {
        try {
            Path directory = SaveFiles.suiteDirectory("rms", Mobile.getPlatform().loader.suitename);
            String[] files = directory.toFile().list((dir, name) ->
                !name.startsWith(".jarcade-") && new File(dir, name).isFile());
            return files == null || files.length == 0 ? null : files;
        } catch (java.io.IOException e) { return null; }
    }

    public static synchronized RecordStore openRecordStore(String recordStoreName, boolean createIfNecessary)
            throws RecordStoreException, RecordStoreNotFoundException {
        Path target;
        try { target = SaveFiles.recordPath(Mobile.getPlatform().loader.suitename, recordStoreName); }
        catch (java.io.IOException e) { throw new RecordStoreException(e.getMessage()); }
        RecordStore existing = opened.get(target);
        if (existing != null) { existing.openCount++; return existing; }
        RecordStore store = new RecordStore(recordStoreName, createIfNecessary);
        opened.put(target, store);
        return store;
    }

    public static RecordStore openRecordStore(String recordStoreName, boolean createIfNecessary, int authmode, boolean writable)
            throws RecordStoreException, RecordStoreNotFoundException {
        return openRecordStore(recordStoreName, createIfNecessary);
    }

    public static RecordStore openRecordStore(String recordStoreName, String vendorName, String suiteName)
            throws RecordStoreException, RecordStoreNotFoundException {
        // Preserve historical local-suite behavior; cross-suite authorization
        // is not implemented by the legacy emulator.
        return openRecordStore(recordStoreName, false);
    }

	public void removeRecordListener(RecordListener listener)
	{
		listeners.remove(listener);
	}

	public void setMode(int authmode, boolean writable) {  }

    public synchronized void setRecord(int recordId, byte[] newData, int offset, int numBytes)
            throws RecordStoreException, InvalidRecordIDException {
        ensureOpen();
        if (recordId < 1 || recordId >= records.size()) throw new InvalidRecordIDException("Invalid record ID");
        byte[] old = records.get(recordId);
        byte[] replacement = Arrays.copyOfRange(newData, offset, offset + numBytes);
        int oldModified = lastModified, previousVersion = version;
        records.set(recordId, replacement);
        lastModified = recordId; version++;
        try { save(); }
        catch (RecordStoreException e) { records.set(recordId, old); lastModified = oldModified; version = previousVersion; throw e; }
        for (int i = 0; i < listeners.size(); i++) listeners.get(i).recordChanged(this, recordId);
    }


	/* ************************************************************
				RecordEnumeration implementation
	    *********************************************************** */

	private class enumeration implements RecordEnumeration
	{
		private int index;
		private int[] elements;
		private int count;
		private boolean keepupdated;
		RecordFilter filter;
		RecordComparator comparator;

		public enumeration(RecordFilter filter, RecordComparator comparator, boolean keepUpdated)
		{
			keepupdated = keepUpdated;
			index = 0;
			count = 0;

			this.filter = filter;
			this.comparator = comparator;

			filter = filter;

			build();
		}

		private void build()
		{
			elements = new int[records.size()+1];
			for(int i=0; i<records.size()+1; i++) { elements[i] = 1; }
			count = 0;
			if(filter==null)
			{
				//System.out.println("Not Filtered");
				for(int i=1; i<records.size(); i++)
				{
					if(records.get(i).length>0) // not deleted
					{
						elements[count] = i;
						count++;
					}
				}
			}
			else
			{
				//System.out.println("Filtered");
				for(int i=1; i<records.size(); i++)
				{
					if(filter.matches(records.get(i)))
					{
						if(records.get(i).length>0) // not deleted
						{
							elements[count] = i;
							count++;
						}
					}
				}
			}

			int result = 0;
			int temp;
			if(comparator!=null)
			{
				//System.out.println("Comparator");
				for(int i=0; i<count-1; i++)
				{
					for(int j=0; j<count-(1+i); j++)
					{
						result = comparator.compare(records.get(elements[j]), records.get(elements[j+1]));
						if(result==RecordComparator.FOLLOWS)
						{
							temp = elements[j];
							elements[j] = elements[j+1];
							elements[j+1] = temp;
						}

					}
				}
			}
		}

		public void destroy() { }

		public boolean hasNextElement()
		{
			if(keepupdated) { rebuild(); }
			if (index<count)
			{
				return true;
			}
			return false;
		}

		public boolean hasPreviousElement()
		{
			if(keepupdated) { rebuild(); }
			if(index>0)
			{
				return true;
			}
			return false;
		}

		public boolean isKeptUpdated() { return keepupdated; }

		public void keepUpdated(boolean keepUpdated) { keepupdated = keepUpdated; }

		public byte[] nextRecord() throws InvalidRecordIDException
		{
			//System.out.println("> Next Record");
			if(keepupdated) { rebuild(); }
			if(index>=count)
			{
				throw(new InvalidRecordIDException());
			}
			index++;
			return records.get(elements[index-1]);
		}

		public int nextRecordId() throws InvalidRecordIDException
		{
			//System.out.println("> Next Record ID (idx:"+index+" cnt:"+count+")");
			if(keepupdated) { rebuild(); }
			if(index>=count) { throw(new InvalidRecordIDException()); }
			return elements[index];
		}

		public int numRecords()
		{
			//System.out.println("> numRecords()");
			if(keepupdated) { rebuild(); }
			return count;
		}

		public byte[] previousRecord() throws InvalidRecordIDException
		{
			//System.out.println("> Previous Record");
			if(keepupdated) { rebuild(); }
			index--;
			if(index>=0)
			{
				return records.get(elements[index]);
			}
			if(index<0)
			{
				index = count-1;
				return records.get(elements[index]);
			}
			return null;
		}

		public int previousRecordId() throws InvalidRecordIDException
		{
			//System.out.println("> Previous Record ID");
			if(keepupdated) { rebuild(); }
			if(index==0) { throw(new InvalidRecordIDException()); }
			return elements[index-1];
		}

		public void rebuild()
		{
			build();
			if(index >= count) { index = count-1; }
			if(index < 0) { index = 0; }
		}

		public void reset()
		{
			if(keepupdated) { rebuild(); }
			index = 0;
		}
	}
}
